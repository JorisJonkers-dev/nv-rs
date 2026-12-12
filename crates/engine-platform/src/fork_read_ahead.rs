//! Fork: archive reads made ahead on the asset services pool (nv-rs#254, docs/fork/ASSET-POOL.md,
//! "Archive reads"). Off unless `NV_ARCHIVE_READ_AHEAD` turns it on ([`setting`]).
//!
//! Each time a file task goes into the loader's task map (`00c3fb50`, after its insert and before
//! the loading thread is signalled) the queuing thread runs the loader's queue consumer
//! (`engine_core::loader_jobs::set_on_queued`): [`on_queued`] takes the archive read that task
//! will make (`task_read`, offset and size of its archive record), finds the archive's file on
//! this system once (`archive_path`, then
//! `host_paths::host_path`, the path `files.rs` opens) and hands every read not handed on before
//! to the pool as a `Priority::Ahead` job. The job reads those bytes through its own handle on the
//! archive and drops them: what it leaves behind is the operating system's file cache holding
//! them, so the loading thread's own read (`ReadFile` in `files.rs`, unchanged) is a copy from
//! memory instead of a wait on the disk. Nothing the game reads changes, and nothing waits for a
//! job: a job not run yet when its task runs only costs a second read from the cache.
//!
//! The counters ([`ReadAhead::line`]) go to the log at the end of the run and every
//! [`LINE_EVERY`] reads, so a load can be timed with the setting off and on (the hitch log's load
//! lines) and the read-ahead's share seen: the reads handed on, read, their bytes and the
//! workers' time, the ones left out (already handed on, too big, over the bytes in flight, an
//! archive that could not be opened) and the queuing threads' own time in the consumer.
//!
//! Before nv-rs#1351 a snapshot of the task map at each `UpdateQueue` looked for queued tasks and
//! never found one: the one loading thread takes a task as soon as it is signalled, and main
//! drains what is left itself (`LoadQueuedPriority`) before its next `UpdateQueue`. A read only
//! gains when several tasks are queued before the loading thread reaches them (a cell's load).

use engine_core::loader_jobs::QueuedRead;
use engine_core::Engine;
use fork_assets::{Pool, Priority};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// A read larger than this is left to the loading thread (a whole archive-sized record is no
/// read-ahead, and the bytes in flight stay bounded).
pub const MAX_READ: u32 = 32 << 20;
/// The most bytes handed on and not read yet; reads past it are not read ahead.
pub const MAX_IN_FLIGHT: u64 = 128 << 20;
/// How many reads handed on are remembered, so a task queued again for the same record is not
/// read again.
pub const SEEN_LIMIT: usize = 8192;
/// A counters line every this many reads handed on (and one at the end of the run).
pub const LINE_EVERY: u64 = 4096;
/// The bytes a job reads at a time.
const CHUNK: usize = 1 << 20;

/// Whether an `NV_ARCHIVE_READ_AHEAD` value turns the read-ahead on: `on`, `1`, `auto`, `true`
/// or `yes`. Anything else (unset, `off`, `0`, unreadable) leaves it off and installs no queue
/// consumer. (A number once said how many queued reads a frame's snapshot looked at; the
/// snapshot found none in the game, nv-rs#1351, and each read is now taken as it is queued.)
pub fn setting(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "on" | "1" | "auto" | "true" | "yes"
        )
    })
}

/// The read-ahead's counters (all since the start).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Queued tasks looked at, and the queuing threads' time in them (microseconds).
    pub snapshots: u64,
    pub main_us: u64,
    /// Archive reads those tasks make.
    pub seen: u64,
    /// Reads handed to the pool.
    pub queued: u64,
    /// Left out: handed on before, larger than [`MAX_READ`], over [`MAX_IN_FLIGHT`], an archive
    /// whose path could not be read or whose file could not be opened.
    pub repeated: u64,
    pub too_big: u64,
    pub over_cap: u64,
    pub no_file: u64,
    /// Jobs that read all their bytes, the bytes read and the workers' time (microseconds).
    pub read: u64,
    pub bytes: u64,
    pub read_us: u64,
    /// Jobs whose read failed or ended before the size (a record past the archive's end).
    pub failed: u64,
}

#[derive(Default)]
struct Counters {
    snapshots: AtomicU64,
    main_us: AtomicU64,
    seen: AtomicU64,
    queued: AtomicU64,
    repeated: AtomicU64,
    too_big: AtomicU64,
    over_cap: AtomicU64,
    no_file: AtomicU64,
    read: AtomicU64,
    bytes: AtomicU64,
    read_us: AtomicU64,
    failed: AtomicU64,
}

fn add(c: &AtomicU64, n: u64) {
    c.fetch_add(n, Ordering::Relaxed);
}

#[derive(Default)]
struct State {
    /// Reads handed on (archive file, offset, size), oldest first, at most [`SEEN_LIMIT`].
    seen: HashSet<(PathBuf, u64, u32)>,
    order: VecDeque<(PathBuf, u64, u32)>,
    /// Each archive file's handle (`None`: it could not be opened, not tried again).
    files: HashMap<PathBuf, Option<Arc<File>>>,
    /// Each archive path as the game names it, on this system.
    paths: HashMap<String, PathBuf>,
    /// Bytes handed on and not read yet.
    in_flight: u64,
}

struct Inner {
    state: Mutex<State>,
    idle: Condvar,
    counters: Counters,
}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The read-ahead: the reads handed on and the archive files' handles.
pub struct ReadAhead {
    pool: &'static Pool,
    /// The game's archive path on this system (`host_paths::host_path` in the game run).
    resolve: fn(&str) -> PathBuf,
    inner: Arc<Inner>,
}

impl ReadAhead {
    /// A read-ahead handing its reads to `pool`, finding archive paths with `resolve`.
    pub fn new(pool: &'static Pool, resolve: fn(&str) -> PathBuf) -> ReadAhead {
        ReadAhead {
            pool,
            resolve,
            inner: Arc::new(Inner {
                state: Mutex::new(State::default()),
                idle: Condvar::new(),
                counters: Counters::default(),
            }),
        }
    }

    /// Hands `reads` on (in the order their tasks were queued); `name_of` gives an
    /// archive's path as the game opened it (`archive_path`), asked once per archive a call.
    pub fn take(&self, reads: &[QueuedRead], mut name_of: impl FnMut(u32) -> Option<String>) {
        let mut archives: HashMap<u32, Option<PathBuf>> = HashMap::new();
        for read in reads {
            add(&self.inner.counters.seen, 1);
            let path = archives
                .entry(read.archive)
                .or_insert_with(|| name_of(read.archive).map(|name| self.path_of(&name)))
                .clone();
            match path {
                Some(path) => self.offer(&path, read.offset, read.size),
                None => add(&self.inner.counters.no_file, 1),
            }
        }
    }

    fn path_of(&self, name: &str) -> PathBuf {
        let mut s = lock(&self.inner.state);
        if let Some(p) = s.paths.get(name) {
            return p.clone();
        }
        let p = (self.resolve)(name);
        s.paths.insert(name.to_owned(), p.clone());
        p
    }

    /// Hands one read on: `size` bytes at `offset` of the archive file `path`, unless it was
    /// handed on before, is too big, would pass the bytes in flight or the file cannot be opened.
    pub fn offer(&self, path: &Path, offset: u64, size: u32) {
        let c = &self.inner.counters;
        if size > MAX_READ {
            add(&c.too_big, 1);
            return;
        }
        let key = (path.to_path_buf(), offset, size);
        let file = {
            let mut s = lock(&self.inner.state);
            if s.seen.contains(&key) {
                add(&c.repeated, 1);
                return;
            }
            if s.in_flight + u64::from(size) > MAX_IN_FLIGHT {
                add(&c.over_cap, 1);
                return;
            }
            let file = s
                .files
                .entry(key.0.clone())
                .or_insert_with(|| File::open(path).ok().map(Arc::new))
                .clone();
            let Some(file) = file else {
                add(&c.no_file, 1);
                return;
            };
            if s.order.len() == SEEN_LIMIT {
                if let Some(old) = s.order.pop_front() {
                    s.seen.remove(&old);
                }
            }
            s.seen.insert(key.clone());
            s.order.push_back(key);
            s.in_flight += u64::from(size);
            file
        };
        add(&c.queued, 1);
        if c.queued.load(Ordering::Relaxed) % LINE_EVERY == 0 {
            say(&self.line());
        }
        let inner = Arc::clone(&self.inner);
        self.pool.spawn_detached(Priority::Ahead, move || {
            let start = Instant::now();
            let got = read_at(&file, offset, size as usize);
            let c = &inner.counters;
            match got {
                Ok(n) if n == size as usize => {
                    add(&c.read, 1);
                    add(&c.bytes, n as u64);
                }
                _ => add(&c.failed, 1),
            }
            add(&c.read_us, micros(start.elapsed()));
            let mut s = lock(&inner.state);
            s.in_flight -= u64::from(size);
            if s.in_flight == 0 {
                inner.idle.notify_all();
            }
        });
    }

    /// Adds one queued task looked at, in the queuing thread's time `took`.
    fn snapshot_took(&self, took: Duration) {
        add(&self.inner.counters.snapshots, 1);
        add(&self.inner.counters.main_us, micros(took));
    }

    /// Waits until every read handed on has been read, at most `limit`; answers whether none is left.
    pub fn settle(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut s = lock(&self.inner.state);
        while s.in_flight != 0 {
            let now = Instant::now();
            if now >= end {
                return false;
            }
            s = self
                .inner
                .idle
                .wait_timeout(s, end - now)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        true
    }

    /// The counters so far.
    pub fn counts(&self) -> Counts {
        let c = &self.inner.counters;
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        Counts {
            snapshots: g(&c.snapshots),
            main_us: g(&c.main_us),
            seen: g(&c.seen),
            queued: g(&c.queued),
            repeated: g(&c.repeated),
            too_big: g(&c.too_big),
            over_cap: g(&c.over_cap),
            no_file: g(&c.no_file),
            read: g(&c.read),
            bytes: g(&c.bytes),
            read_us: g(&c.read_us),
            failed: g(&c.failed),
        }
    }

    /// The counters as one log line.
    pub fn line(&self) -> String {
        line(&self.counts())
    }
}

/// The counters line the log gets.
pub fn line(c: &Counts) -> String {
    format!(
        "archive read-ahead: {} queued tasks ({:.1} ms on the queuing threads), {} reads seen, {} handed on, {} read \
         ({:.1} MB, {:.1} ms on the pool), {} failed; left out: {} handed on before, {} too big, \
         {} over the bytes in flight, {} without a file",
        c.snapshots,
        c.main_us as f64 / 1000.0,
        c.seen,
        c.queued,
        c.read,
        c.bytes as f64 / f64::from(1u32 << 20),
        c.read_us as f64 / 1000.0,
        c.failed,
        c.repeated,
        c.too_big,
        c.over_cap,
        c.no_file,
    )
}

fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

fn say(line: &str) {
    fork_log::log(fork_log::Level::Info, "assets", format_args!("{line}"));
}

/// Reads `size` bytes at `offset` of `file` (its own position untouched on Unix), a chunk at a
/// time into one buffer; answers how many were read before the end of the file.
fn read_at(file: &File, offset: u64, size: usize) -> std::io::Result<usize> {
    thread_local! {
        static BUF: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    BUF.with(|buf| {
        let mut buf = buf.borrow_mut();
        buf.resize(CHUNK, 0);
        let mut done = 0;
        while done < size {
            let want = (size - done).min(CHUNK);
            let n = read_some(file, &mut buf[..want], offset + done as u64)?;
            if n == 0 {
                break;
            }
            done += n;
        }
        Ok(done)
    })
}

#[cfg(unix)]
fn read_some(file: &File, buf: &mut [u8], at: u64) -> std::io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, at)
}

#[cfg(windows)]
fn read_some(file: &File, buf: &mut [u8], at: u64) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, at)
}

/// The run's read-ahead, set by [`install`].
static GLOBAL: OnceLock<Option<ReadAhead>> = OnceLock::new();

/// The queue consumer: the read a task just queued will make, handed on (on the queuing thread,
/// before the loading thread is signalled).
fn on_queued(e: &mut Engine, task: u32) {
    let Some(Some(ra)) = GLOBAL.get() else {
        return;
    };
    let start = Instant::now();
    if let Some(read) = engine_core::loader_jobs::task_read(e, task) {
        ra.take(&[read], |a| engine_core::loader_jobs::archive_path(e, a));
    }
    ra.snapshot_took(start.elapsed());
}

fn exit_line() {
    if let Some(Some(ra)) = GLOBAL.get() {
        say(&ra.line());
    }
}

/// Reads `NV_ARCHIVE_READ_AHEAD` once and, when it is on and the pool is too, installs
/// [`on_queued`] as the loader's queue consumer and the counters line at the end of the run.
pub fn install() {
    GLOBAL.get_or_init(|| {
        if !setting(std::env::var("NV_ARCHIVE_READ_AHEAD").ok().as_deref()) {
            return None;
        }
        let Some(pool) = fork_assets::global() else {
            say("archive read-ahead: off, the asset services pool is off (NV_ASSET_POOL)");
            return None;
        };
        engine_core::loader_jobs::set_on_queued(on_queued);
        crate::on_exit(exit_line);
        say(&format!(
            "archive read-ahead: on, each archive read handed on as its task is queued, {} pool workers",
            pool.workers()
        ));
        Some(ReadAhead::new(pool, crate::host_paths::host_path))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pool() -> &'static Pool {
        static POOL: OnceLock<Pool> = OnceLock::new();
        POOL.get_or_init(|| Pool::new(2))
    }

    /// A folder of this test's own, removed when dropped.
    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A synthetic archive: `len` bytes, byte `i` is `i % 251`, in a new folder.
    fn archive(name: &str, len: usize) -> (Dir, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "nv-read-ahead-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let mut f = File::create(&path).unwrap();
        let bytes: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        f.write_all(&bytes).unwrap();
        (Dir(dir), path)
    }

    fn read(archive: u32, offset: u64, size: u32) -> QueuedRead {
        QueuedRead {
            archive,
            offset,
            size,
        }
    }

    #[test]
    fn the_setting_is_off_unless_asked_for() {
        assert!(!setting(None));
        for off in ["", "off", "0", "no", "nonsense", "200"] {
            assert!(!setting(Some(off)), "{off:?}");
        }
        for on in ["on", " 1 ", "auto", "TRUE"] {
            assert!(setting(Some(on)), "{on:?}");
        }
    }

    #[test]
    fn queued_reads_of_a_synthetic_archive_are_read_on_the_pool_once() {
        let (_dir, path) = archive("Mod - Main.bsa", 3 << 20);
        let ra = ReadAhead::new(pool(), |p| PathBuf::from(p));
        let name = path.to_string_lossy().into_owned();
        let reads = [
            read(0x100, 0, 1000),
            read(0x100, 1 << 20, 2 << 20),
            read(0x100, 5000, 1),
        ];
        let mut asked = 0;
        ra.take(&reads, |a| {
            asked += 1;
            (a == 0x100).then(|| name.clone())
        });
        assert_eq!(asked, 1, "the archive's path is read once a snapshot");
        assert!(ra.settle(Duration::from_secs(10)));
        let c = ra.counts();
        assert_eq!((c.seen, c.queued, c.read, c.failed), (3, 3, 3, 0));
        assert_eq!(c.bytes, 1000 + (2 << 20) + 1);
        // The next snapshot sees the same tasks still queued: nothing is read again.
        ra.take(&reads, |_| Some(name.clone()));
        assert!(ra.settle(Duration::from_secs(10)));
        let c = ra.counts();
        assert_eq!((c.seen, c.queued, c.repeated, c.read), (6, 3, 3, 3));
    }

    #[test]
    fn reads_past_the_end_too_big_or_without_a_file_are_counted_not_read() {
        let (_dir, path) = archive("Short.bsa", 4096);
        let ra = ReadAhead::new(pool(), |p| PathBuf::from(p));
        ra.offer(&path, 4000, 1000);
        ra.offer(&path, 0, MAX_READ + 1);
        ra.offer(&path.with_file_name("Absent.bsa"), 0, 16);
        ra.take(&[read(0x200, 0, 16)], |_| None);
        assert!(ra.settle(Duration::from_secs(10)));
        let c = ra.counts();
        assert_eq!(
            (c.queued, c.read, c.failed, c.too_big, c.no_file),
            (1, 0, 1, 1, 2)
        );
        assert!(ra.line().contains("1 failed"), "{}", ra.line());
    }

    #[test]
    fn the_bytes_in_flight_are_bounded() {
        let (_dir, path) = archive("Big.bsa", 16);
        let ra = ReadAhead::new(pool(), |p| PathBuf::from(p));
        // Fill the bound by hand, as reads not finished yet would.
        lock(&ra.inner.state).in_flight = MAX_IN_FLIGHT - 8;
        ra.offer(&path, 0, 16);
        assert_eq!(ra.counts().over_cap, 1);
        assert_eq!(ra.counts().queued, 0);
        lock(&ra.inner.state).in_flight = 0;
        // Left out over the bound, it is handed on at a later snapshot.
        ra.offer(&path, 0, 16);
        assert!(ra.settle(Duration::from_secs(10)));
        assert_eq!(ra.counts().read, 1);
    }

    #[test]
    fn the_paths_are_resolved_once_per_archive_name() {
        static CALLS: AtomicU64 = AtomicU64::new(0);
        fn resolve(game: &str) -> PathBuf {
            CALLS.fetch_add(1, Ordering::Relaxed);
            PathBuf::from(game)
        }
        let (_dir, path) = archive("Once.bsa", 64);
        let name = path.to_string_lossy().into_owned();
        let ra = ReadAhead::new(pool(), resolve);
        for offset in 0..4 {
            ra.take(&[read(0x300, offset, 4)], |_| Some(name.clone()));
        }
        assert!(ra.settle(Duration::from_secs(10)));
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(ra.counts().read, 4);
    }
}
