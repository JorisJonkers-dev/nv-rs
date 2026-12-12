// SPDX-License-Identifier: GPL-3.0-only
//! The model loader's per-frame work and the garbage collection pass as jobs (nv-rs#941): the main
//! loop's three calls go through here. With stepped threads and the switch on, each is posted to
//! the stepped component helper (the one Havok's step uses) and joined before the next game call,
//! so the call order, the guest locks (the garbage collector's critical section and the model
//! loader's lock), the x87 control word and the virtual clock are the same as in an inline call. No
//! game thread runs between a post and its join: the join ends the load's uploads before the draw
//! that needs them.
//!
//! Real threads run the calls inline: ADR-0015 keeps a component's real threads off by default
//! until its race campaign passes. `NV_LOADER_JOBS=1` turns the stepped helper on for an A/B run;
//! the default is off, so recordings keep the reference path. The variable is one of the host's
//! test variables (`host::fixes::TEST_VARIABLES`), so a run that sets it is a test run: without an
//! `NV_PRESET` it runs vanilla, and a launcher's play run that has it exported is taken as a test. The job body forwards the same words
//! to the same translated function and adds no float arithmetic; typed code moved here later must
//! keep ADR-0014's f64 locals rounded at each f32 store.

use crate::{real_threads, Engine};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock};

/// IOManager::UpdateQueue: finishes queued loads, including the model loader's walk.
const UPDATE_QUEUE: u32 = 0x00c3_dbf0;
/// GarbageCollector::Update.
const GC_UPDATE: u32 = 0x0086_8850;
/// GarbageCollector::ClearTempEffects.
const GC_CLEAR_TEMP_EFFECTS: u32 = 0x0086_8d10;

/// Off until the race campaign for these jobs passes (ADR-0015). Read once, before the first frame.
static JOBS_ON: AtomicBool = AtomicBool::new(false);
static JOBS_READ: Once = Once::new();

/// Whether a stepped run gives the loader and the collector a thread of their own.
pub fn jobs_on() -> bool {
    JOBS_READ.call_once(|| {
        JOBS_ON.store(
            std::env::var("NV_LOADER_JOBS").is_ok_and(|v| matches!(v.trim(), "1" | "on")),
            Ordering::Relaxed,
        );
    });
    JOBS_ON.load(Ordering::Relaxed)
}

/// Selects the path for a test run (one run per test binary). Test-only: it changes a process-wide
/// flag and races with a run already in progress; never call it from game code.
#[doc(hidden)]
pub fn set_jobs_on_for_test(on: bool) {
    JOBS_READ.call_once(|| {});
    JOBS_ON.store(on, Ordering::Relaxed);
}

/// Whether a job is posted to the component helper and not joined yet.
pub fn loader_posted() -> bool {
    real_threads::loader_posted()
}

/// Runs one of the frame calls, on the component helper when the run allows it. The poster joins
/// before returning: no other game thread can run between the post and the call's place in the call
/// order.
/// A helper that refuses the job leaves the call on the poster.
fn run(e: &mut Engine, addr: u32, words: &[u32]) {
    if !jobs_on() || e.real.is_some() || !real_threads::loader_post_ready(e) {
        e.call(addr, words);
        return;
    }
    let job_words = words.to_vec();
    let posted = real_threads::post_loader(
        e,
        Box::new(move |w| {
            w.call(addr, &job_words);
        }),
    );
    if posted {
        real_threads::join_loader(e);
    } else {
        e.call(addr, words);
    }
}

/// The per-frame IOManager::UpdateQueue call, with `manager` as its one word. A snapshot consumer
/// ([`set_snapshot`]) runs first, on main, before the call is posted or made.
pub fn update_queue(e: &mut Engine, manager: u32) {
    if let Some(f) = SNAPSHOT.get() {
        f(e);
    }
    run(e, UPDATE_QUEUE, &[manager]);
}

/// One archive read a loading thread has still to make: a queued file task's archive record, as
/// `QueuedFileEntry::GetFile` (`00c3cff0`) will read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueuedRead {
    /// The `Archive` (guest address) whose directories hold the record: the first listed archive,
    /// as `00af6910` finds it when the task runs. Read its path once with [`archive_path`].
    pub archive: u32,
    /// Where the stored file starts in the archive: the record's whole offset word (`+0xc`). Bit 31
    /// is the original's mark and only an offset bit with the direct file access row; no archive
    /// under 2 GB sets it.
    pub offset: u64,
    /// The stored (compressed when the archive says so) size: the record's size word (`+8`), low
    /// 30 bits, as `make_file` (`archive.rs`) passes it to the file object.
    pub size: u32,
}

/// What the platform layer runs on main at each [`update_queue`], before the queue's call: it may
/// call [`queued_reads`] and [`archive_path`] and hand the plain values on.
pub type Snapshot = fn(&mut Engine);

static SNAPSHOT: OnceLock<Snapshot> = OnceLock::new();

/// Installs the snapshot consumer (the first one set stays). Without one nothing is read.
pub fn set_snapshot(f: Snapshot) {
    let _ = SNAPSHOT.set(f);
}

/// What the platform layer runs on the queuing thread each time a task has gone into the loader's
/// task map (`00c3fb50`, after its insert and before the loading thread is signalled): it may call
/// [`task_read`] and [`archive_path`] and hand the plain values on.
pub type Queued = fn(&mut Engine, u32);

static QUEUED: OnceLock<Queued> = OnceLock::new();

/// Installs the queue consumer (the first one set stays). Without one nothing is read.
pub fn set_on_queued(f: Queued) {
    let _ = QUEUED.set(f);
}

/// `00c3fb50` put `task` in the task map: the queue consumer, when one is installed, sees it.
/// A snapshot at [`update_queue`] finds the map empty in the game (nv-rs#1351): the one loading
/// thread takes each task as it is signalled, and main drains the rest itself
/// (`LoadQueuedPriority`) before its next `UpdateQueue`; the queuing is the one moment a task's
/// archive read is known and not made yet.
pub fn task_queued(e: &mut Engine, task: u32) {
    if let Some(f) = QUEUED.get() {
        f(e, task);
    }
}

/// The `IOManager` pointer (`.data`); the manager is its own task map (`BSTaskManager`).
const IO_MANAGER: u32 = 0x0120_2d98;
/// The task map's bucket count (`+8`) and its array of bucket heads (`+0xc`), as
/// `BSTaskManagerThread::ThreadUpdate` (`00c410b0`) and the map's first-in-bucket (`00c42380`)
/// read them. A node: the stored key (`+0`, 8 bytes), the task (`+8`), the next node (`+0xc`, bit 0
/// set when the node is marked removed).
const MAP_BUCKETS: u32 = 0x8;
const MAP_HEADS: u32 = 0xc;
const NODE_TASK: u32 = 0x8;
const NODE_NEXT: u32 = 0xc;
/// A task's state (`+0xc`): 1 is queued and not taken; a loading thread moves it to 3 when it takes
/// it (`00c410b0`'s compare-exchange).
const TASK_STATE: u32 = 0xc;
const TASK_QUEUED: u32 = 1;
/// `QueuedFileEntry::pFileEntry` (Xbox PDB, `+0x2c`): the archive record, found when the task is
/// made (`00c3cf60`, called by each subclass's constructor), not when it runs.
const TASK_FILE_ENTRY: u32 = 0x2c;
/// The vtables of `QueuedFileEntry` and the classes derived from it (RTTI), the tasks that hold a
/// `pFileEntry`: `QueuedFileEntry`, `QueuedTexture`, `QueuedTreeBillboard`, `QueuedModel`,
/// `QueuedTreeModel`, `QueuedKF`, `QueuedAnimIdle`, `QueuedReplacementKF`, `QueuedFileLoad`,
/// `QueuedFaceGenFile`, `SkyTask`, `BGSDistantObjectBlockLoadTask`, `BGSDistantTreeBlockLoadTask`,
/// `BGSTerrainChunkLoadTask`, `RadioConvTask`, `LipTask`, `AudioLoadTask`. Other tasks in the map
/// (`QueuedReference`, plain `QueuedFile`) have no record there.
const FILE_ENTRY_VTABLES: [u32; 17] = [
    0x010c_1554,
    0x0101_6788,
    0x0101_698c,
    0x0101_6890,
    0x0101_69d4,
    0x0101_6a48,
    0x0101_6a80,
    0x0101_6ac0,
    0x0101_6dc4,
    0x0101_6e1c,
    0x0104_f118,
    0x0106_dc3c,
    0x0106_ded0,
    0x0106_e1dc,
    0x0107_cf18,
    0x0108_85b8,
    0x010a_3718,
];
/// A record: its size word (`+8`; bit 30 toggles compression against the archive's flag) and its
/// offset word (`+0xc`); 16 bytes each.
const RECORD_SIZE: u32 = 0x8;
const RECORD_OFFSET: u32 = 0xc;
const SIZE_BITS: u32 = 0x3fff_ffff;
/// The listed archives (`.data`, nodes of `(archive, next)`), the `Archive`'s directory count
/// (`+0x170`) and directories (`+0x184`, 16 bytes each: the file count at `+8`, the first record at
/// `+0xc`), as `00af6910` and `00afdc00`/`00afdbc0` test that an archive holds a record.
const ARCHIVE_LIST: u32 = 0x011f_8160;
const ARCHIVE_DIRECTORIES: u32 = 0x170;
const ARCHIVE_DIRECTORY_ARRAY: u32 = 0x184;
/// `BSFile::pFileName` (`+0x44`, 260 characters): the archive's path.
const ARCHIVE_PATH: u32 = 0x44;
const PATH_LEN: u32 = 260;
/// The most nodes, archives and directories one snapshot looks at: the walk reads lists other
/// threads change, so it is bounded whatever it finds.
const WALK_LIMIT: u32 = 1 << 16;

/// The word at `addr`, or `None` when any of its bytes is unmapped.
fn word(e: &Engine, addr: u32) -> Option<u32> {
    let last = addr.checked_add(3)?;
    (e.mem.is_mapped(addr) && e.mem.is_mapped(last)).then(|| e.mem.u32(addr))
}

/// The first listed archive whose directories hold `record` (`00af6910` with any type), read
/// without its lock or references.
fn record_owner(e: &Engine, record: u32) -> Option<u32> {
    let mut node = word(e, ARCHIVE_LIST)?;
    let mut budget = WALK_LIMIT;
    while node != 0 && budget > 0 {
        budget -= 1;
        let archive = word(e, node)?;
        if archive != 0 {
            let count = word(e, archive + ARCHIVE_DIRECTORIES)?.min(budget);
            let directories = word(e, archive + ARCHIVE_DIRECTORY_ARRAY)?;
            for index in 0..count {
                let directory = directories.wrapping_add(index.wrapping_mul(16));
                let files = word(e, directory.wrapping_add(8))?;
                let start = word(e, directory.wrapping_add(0xc))?;
                let end = (files << 4).wrapping_add(start);
                if record >= start && record < end {
                    return Some(archive);
                }
            }
        }
        node = word(e, node.wrapping_add(4))?;
    }
    None
}

/// The next `max` archive reads the loading threads have still to make, in the order they take
/// tasks (`00c410b0`: bucket by bucket from 0, each bucket's list in its order; the first task
/// still queued). Main calls it (the snapshot consumer, at [`update_queue`]); it only reads guest
/// memory, takes no lock and keeps no pointer past the call.
///
/// Settled from the code: the record is resolved when the task is made (`00c3cf60` stores
/// `pFileEntry`, and `GenerateKey` `00c3d440` builds the queue key from its offset), so its offset
/// and size are known while the task waits; only the owning archive is looked up when the task
/// runs (`00af6340` through `00af6910`), and that lookup is a read of the archive list, done here
/// the same way. A task with no record (a loose file, read by name through `FileFinder`) has no
/// archive offset and is left out, as is a record no listed archive holds.
///
/// With real threads the loading threads change the map while this reads it: a removed node is
/// only marked and its memory kept until the retired lists free it, so a read can see a task
/// that has just been taken or miss one just queued; every read is checked to be mapped and the
/// walk is bounded. The answer is a hint for reading ahead, never a promise.
pub fn queued_reads(e: &Engine, max: usize) -> Vec<QueuedRead> {
    let mut reads = Vec::new();
    if max == 0 {
        return reads;
    }
    let Some(map) = word(e, IO_MANAGER).filter(|&m| m != 0) else {
        return reads;
    };
    let (Some(buckets), Some(heads)) = (word(e, map + MAP_BUCKETS), word(e, map + MAP_HEADS))
    else {
        return reads;
    };
    let mut budget = WALK_LIMIT;
    for bucket in 0..buckets.min(WALK_LIMIT) {
        let Some(mut node) = word(e, heads.wrapping_add(bucket.wrapping_mul(4))) else {
            return reads;
        };
        node &= !1;
        while node != 0 && budget > 0 {
            budget -= 1;
            let Some(next) = word(e, node.wrapping_add(NODE_NEXT)) else {
                break;
            };
            if next & 1 == 0 {
                if let Some(read) = node_read(e, node) {
                    reads.push(read);
                    if reads.len() == max {
                        return reads;
                    }
                }
            }
            node = next & !1;
        }
    }
    reads
}

/// The read of the task at `node`, when it is a queued file task with an archive record.
fn node_read(e: &Engine, node: u32) -> Option<QueuedRead> {
    let task = word(e, node.wrapping_add(NODE_TASK)).filter(|&t| t != 0)?;
    task_read(e, task)
}

/// The archive read `task` will make, when it is a queued file task (state 1) with an archive
/// record a listed archive holds: as [`queued_reads`] reads each task of the map.
pub fn task_read(e: &Engine, task: u32) -> Option<QueuedRead> {
    if task == 0 || !FILE_ENTRY_VTABLES.contains(&word(e, task)?) {
        return None;
    }
    if word(e, task.wrapping_add(TASK_STATE))? != TASK_QUEUED {
        return None;
    }
    let record = word(e, task.wrapping_add(TASK_FILE_ENTRY)).filter(|&r| r != 0)?;
    let size = word(e, record.wrapping_add(RECORD_SIZE))? & SIZE_BITS;
    let offset = u64::from(word(e, record.wrapping_add(RECORD_OFFSET))?);
    let archive = record_owner(e, record)?;
    Some(QueuedRead {
        archive,
        offset,
        size,
    })
}

/// The path of `archive` (an `Archive` from [`queued_reads`]), as the game opened it: its
/// `BSFile::pFileName`, up to the first zero.
pub fn archive_path(e: &Engine, archive: u32) -> Option<String> {
    let start = archive.checked_add(ARCHIVE_PATH)?;
    let mut bytes = Vec::new();
    for at in start..start.checked_add(PATH_LEN)? {
        if !e.mem.is_mapped(at) {
            return None;
        }
        match e.mem.u8(at) {
            0 => return Some(String::from_utf8_lossy(&bytes).into_owned()),
            b => bytes.push(b),
        }
    }
    None
}

/// The frame's GarbageCollector::Update call.
pub fn garbage_collector_update(e: &mut Engine) {
    run(e, GC_UPDATE, &[]);
}

/// The frame's GarbageCollector::ClearTempEffects call.
pub fn garbage_collector_clear_temp_effects(e: &mut Engine) {
    run(e, GC_CLEAR_TEMP_EFFECTS, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ret;

    /// `QueuedTexture`'s and `QueuedModel`'s vtables (file tasks) and `QueuedReference`'s (not one).
    const TEXTURE: u32 = 0x0101_6788;
    const MODEL: u32 = 0x0101_6890;
    const REFERENCE: u32 = 0x0101_6ba4;

    /// A world with the IO manager's map (`buckets` heads) and the listed archives `archives`, each
    /// with one directory of `files` records; answers the map's head array and each archive's
    /// address and first record.
    struct World {
        e: Engine,
        heads: u32,
        archives: Vec<(u32, u32)>,
    }

    fn world(buckets: u32, archives: &[&str], files: u32) -> World {
        let mut e = Engine::new();
        e.mem.map(IO_MANAGER & !0xfff, 0x1000);
        e.mem.map(ARCHIVE_LIST & !0xfff, 0x1000);
        let map = e.mem.alloc(0x80);
        e.mem.set_u32(IO_MANAGER, map);
        let heads = e.mem.alloc(4 * buckets);
        e.mem.set_u32(map + MAP_BUCKETS, buckets);
        e.mem.set_u32(map + MAP_HEADS, heads);
        let mut made = Vec::new();
        let mut next = 0;
        for name in archives.iter().rev() {
            let archive = e.mem.alloc(0x1d0);
            for (i, b) in name.bytes().chain([0]).enumerate() {
                e.mem.set_u8(archive + ARCHIVE_PATH + i as u32, b);
            }
            let directories = e.mem.alloc(16);
            let records = e.mem.alloc(16 * files);
            e.mem.set_u32(directories + 8, files);
            e.mem.set_u32(directories + 0xc, records);
            e.mem.set_u32(archive + ARCHIVE_DIRECTORIES, 1);
            e.mem
                .set_u32(archive + ARCHIVE_DIRECTORY_ARRAY, directories);
            let node = e.mem.alloc(8);
            e.mem.set_u32(node, archive);
            e.mem.set_u32(node + 4, next);
            next = node;
            made.push((archive, records));
        }
        made.reverse();
        e.mem.set_u32(ARCHIVE_LIST, next);
        World {
            e,
            heads,
            archives: made,
        }
    }

    impl World {
        /// Record `index` of archive `archive`, with its size and offset words.
        fn record(&mut self, archive: usize, index: u32, size: u32, offset: u32) -> u32 {
            let record = self.archives[archive].1 + 16 * index;
            self.e.mem.set_u32(record + RECORD_SIZE, size);
            self.e.mem.set_u32(record + RECORD_OFFSET, offset);
            record
        }

        /// A task with `vtable`, `state` and `record`.
        fn task(&mut self, vtable: u32, state: u32, record: u32) -> u32 {
            let task = self.e.mem.alloc(0x40);
            self.e.mem.set_u32(task, vtable);
            self.e.mem.set_u32(task + TASK_STATE, state);
            self.e.mem.set_u32(task + TASK_FILE_ENTRY, record);
            task
        }

        /// Bucket `bucket`'s list: its tasks in order, each with whether its node is marked
        /// removed (the mark is bit 0 of the node's next word).
        fn bucket(&mut self, bucket: u32, tasks: &[(u32, bool)]) -> Vec<u32> {
            let nodes: Vec<u32> = tasks.iter().map(|_| self.e.mem.alloc(0x10)).collect();
            for (i, (task, removed)) in tasks.iter().enumerate() {
                let next = nodes.get(i + 1).copied().unwrap_or(0);
                self.e.mem.set_u32(nodes[i] + NODE_TASK, *task);
                self.e
                    .mem
                    .set_u32(nodes[i] + NODE_NEXT, next | u32::from(*removed));
            }
            let head = nodes.first().copied().unwrap_or(0);
            self.e.mem.set_u32(self.heads + 4 * bucket, head);
            nodes
        }
    }

    /// A task just queued gives its read as the map's walk would (nv-rs#1351: the read-ahead
    /// takes each task as `00c3fb50` queues it); a taken task, another class, one with no record
    /// and a record no archive holds give none.
    #[test]
    fn a_queued_task_gives_its_archive_read() {
        let mut w = world(1, &["Data\\A.bsa"], 2);
        let r = w.record(0, 1, 0x4000_0200, 0x300);
        let stray = w.e.mem.alloc(16);
        let queued = w.task(TEXTURE, TASK_QUEUED, r);
        let a = w.archives[0].0;
        assert_eq!(
            task_read(&w.e, queued),
            Some(QueuedRead {
                archive: a,
                offset: 0x300,
                size: 0x200
            })
        );
        for task in [
            w.task(TEXTURE, 3, r),
            w.task(REFERENCE, TASK_QUEUED, r),
            w.task(MODEL, TASK_QUEUED, 0),
            w.task(MODEL, TASK_QUEUED, stray),
            0,
        ] {
            assert_eq!(task_read(&w.e, task), None, "{task:08x}");
        }
    }

    /// The reads come in the order the loading threads take tasks (bucket by bucket, each list in
    /// order), only for file tasks still queued whose record a listed archive holds; a removed
    /// node, a taken task, a task of another class, a task with no record and a record no archive
    /// holds are left out.
    #[test]
    fn the_queued_reads_come_in_the_loading_threads_order() {
        let mut w = world(3, &["Data\\A.bsa", "Data\\B.bsa"], 4);
        let a0 = w.record(0, 0, 0x4000_1000, 0x8000_0010);
        let a1 = w.record(0, 1, 0x200, 0x300);
        let b2 = w.record(1, 2, 0x50, 0x60);
        let stray = w.e.mem.alloc(16);
        w.e.mem.set_u32(stray + RECORD_SIZE, 1);
        let queued_b = w.task(MODEL, TASK_QUEUED, b2);
        let removed = w.task(TEXTURE, TASK_QUEUED, a1);
        let taken = w.task(TEXTURE, 3, a1);
        let reference = w.task(REFERENCE, TASK_QUEUED, a1);
        let loose = w.task(TEXTURE, TASK_QUEUED, 0);
        let unheld = w.task(TEXTURE, TASK_QUEUED, stray);
        let queued_a = w.task(TEXTURE, TASK_QUEUED, a0);
        let queued_a1 = w.task(TEXTURE, TASK_QUEUED, a1);
        w.bucket(0, &[(removed, true), (taken, false), (queued_b, false)]);
        w.bucket(
            2,
            &[
                (reference, false),
                (loose, false),
                (unheld, false),
                (queued_a, false),
                (queued_a1, false),
            ],
        );
        let (a, b) = (w.archives[0].0, w.archives[1].0);
        let all = vec![
            QueuedRead {
                archive: b,
                offset: 0x60,
                size: 0x50,
            },
            QueuedRead {
                archive: a,
                offset: 0x8000_0010,
                size: 0x1000,
            },
            QueuedRead {
                archive: a,
                offset: 0x300,
                size: 0x200,
            },
        ];
        assert_eq!(queued_reads(&w.e, 10), all);
        assert_eq!(queued_reads(&w.e, 2), all[..2]);
        assert_eq!(queued_reads(&w.e, 0), vec![]);
        assert_eq!(archive_path(&w.e, a).as_deref(), Some("Data\\A.bsa"));
        assert_eq!(archive_path(&w.e, b).as_deref(), Some("Data\\B.bsa"));
    }

    /// A list another thread changed under the walk (a next word into unmapped memory, a task
    /// pointer that is not mapped) ends the walk of that bucket without a stop; no manager, no
    /// reads.
    #[test]
    fn a_list_changed_under_the_walk_gives_what_it_could_read() {
        let mut w = world(2, &["Data\\A.bsa"], 2);
        let r = w.record(0, 0, 8, 16);
        let good = w.task(TEXTURE, TASK_QUEUED, r);
        let nodes = w.bucket(0, &[(good, false)]);
        w.e.mem.set_u32(nodes[0] + NODE_NEXT, 0x7ff0_0000);
        w.bucket(1, &[(0x7ff1_0000, false), (good, false)]);
        let read = QueuedRead {
            archive: w.archives[0].0,
            offset: 16,
            size: 8,
        };
        assert_eq!(queued_reads(&w.e, 10), vec![read, read]);
        w.e.mem.set_u32(IO_MANAGER, 0);
        assert_eq!(queued_reads(&w.e, 10), vec![]);
    }

    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

    fn snapshot(e: &mut Engine) {
        assert!(queued_reads(e, 4).len() == 1);
        SEEN.lock().unwrap().push("snapshot");
    }

    fn queue_stand_in(_: &mut Engine, _: &[u32]) -> Ret {
        SEEN.lock().unwrap().push("update queue");
        Ret::default()
    }

    /// The consumer runs on main at each UpdateQueue, before the call, and sees the tasks the call
    /// has not touched yet.
    #[test]
    fn the_snapshot_runs_before_the_queue_call() {
        let mut w = world(1, &["Data\\A.bsa"], 1);
        let r = w.record(0, 0, 8, 16);
        let t = w.task(TEXTURE, TASK_QUEUED, r);
        w.bucket(0, &[(t, false)]);
        w.e.register(UPDATE_QUEUE, queue_stand_in);
        set_snapshot(snapshot);
        update_queue(&mut w.e, 0);
        assert_eq!(*SEEN.lock().unwrap(), ["snapshot", "update queue"]);
    }
}
