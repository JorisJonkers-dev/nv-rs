//! Fork: a missing model, texture or sound named in the log with where it was looked for and the
//! plugins that name it (docs/MODS.md, "Loose files and archive invalidation"). Off unless
//! `NV_MISSING_ASSETS` turns it on ([`setting`]): the game probes for some files it can do
//! without, and how many lines a long mod list gives has not been seen yet (issue #1329).
//!
//! The file finder (`00afe220`, in `engine-bs` and in the typed `archives` family) asks the listed
//! archives first and looks for a loose file only when none holds the path; its last look is
//! `_access`, which ends in `GetFileAttributesA` here. So an asset path under `Data` that
//! `GetFileAttributesA` does not find ([`note_missing`], called by `files.rs`) is one that no
//! listed archive held when the finder asked (unless its caller asked for a loose file only) and
//! that is not loose either: one hook, under both translations.
//!
//! One caller of that `_access` is not a miss: with archive invalidation on (the byte `011acdf9`),
//! an archive lookup that finds a file asks `00afb190` once per record whether a loose copy
//! overrides it, and that look ends in `GetFileAttributesA` for a file the archive holds. On the
//! unmodded game that is most not-found answers (seen in game, nv-rs#1329: 3,894 of 4,097 asset
//! paths of a two-place start were in `Fallout - Textures2.bsa` or another listed archive), so a
//! look made under `00afb190` ([`LOOSE_OVERRIDE_PROBE`]) is not named ([`missing_asset`]).
//!
//! Which plugin asked is not known at that point (the lookup runs long after the record was
//! read), so a background thread looks for the path in the plugins the game opened
//! ([`note_plugin`], from `fork_platform::note_opened`), as the records store it (relative to
//! `Meshes\`, `Textures\`, `Sound\`, ...; case ignored). A path stored only in a compressed record
//! or inside a model's own texture list names no plugin; the line says so.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The file kinds named: models, textures, animations, sounds and voices, trees, face data.
const KINDS: [&str; 12] = [
    "nif", "dds", "kf", "wav", "ogg", "mp3", "spt", "lip", "egm", "egt", "tri", "psa",
];
/// The most missing paths named one by one; the rest are only counted.
pub const MOST_LINES: u64 = 200;
/// How long the thread waits for more missing paths before one look through the plugins.
const GATHER: Duration = Duration::from_millis(500);
/// The bytes of a plugin read at a time.
const CHUNK: usize = 8 << 20;

/// `NV_MISSING_ASSETS`: on for `on`, `1`, `true` or `yes`; off otherwise.
pub fn setting(value: Option<&str>) -> bool {
    matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("on" | "1" | "true" | "yes")
    )
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| setting(std::env::var("NV_MISSING_ASSETS").ok().as_deref()))
}

/// A missing asset: the game's path from `Data` on (shown), and the part a record stores (after
/// the top folder, lower case), or `None` for a path that is not an asset under `Data`.
pub fn asset(game_path: &[u8]) -> Option<(String, Vec<u8>)> {
    let lower: Vec<u8> = game_path
        .iter()
        .map(|b| {
            if *b == b'/' {
                b'\\'
            } else {
                b.to_ascii_lowercase()
            }
        })
        .collect();
    let at = if lower.starts_with(b"data\\") {
        0
    } else {
        lower.windows(6).rposition(|w| w == b"\\data\\")? + 1
    };
    let rest = &lower[at + 5..];
    let ext = rest.rsplit(|b| *b == b'.').next()?;
    if !KINDS.iter().any(|k| k.as_bytes() == ext) || rest.len() == ext.len() {
        return None;
    }
    let stored = match rest.iter().position(|b| *b == b'\\') {
        Some(slash) => rest[slash + 1..].to_vec(),
        None => rest.to_vec(),
    };
    let shown = String::from_utf8_lossy(&game_path[at..]).into_owned();
    Some((shown, stored))
}

/// Which of `needles` (lower case) each plugin file holds, case ignored: for each needle, the
/// indexes of the plugins in `plugins` that hold it. A file that cannot be read holds none.
pub fn scan(plugins: &[PathBuf], needles: &[Vec<u8>]) -> Vec<Vec<usize>> {
    let mut found = vec![Vec::new(); needles.len()];
    let keep = needles.iter().map(Vec::len).max().unwrap_or(1).max(1) - 1;
    for (p, path) in plugins.iter().enumerate() {
        let Ok(mut file) = std::fs::File::open(path) else {
            continue;
        };
        let mut held = vec![false; needles.len()];
        let mut buf: Vec<u8> = Vec::with_capacity(CHUNK + keep);
        let mut chunk = vec![0u8; CHUNK];
        loop {
            let n = match file.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            buf.extend(chunk[..n].iter().map(u8::to_ascii_lowercase));
            for (i, needle) in needles.iter().enumerate() {
                if !held[i] && !needle.is_empty() && contains(&buf, needle) {
                    held[i] = true;
                }
            }
            // Keep the tail a needle could start in.
            let cut = buf.len().saturating_sub(keep);
            buf.drain(..cut);
        }
        for (i, h) in held.into_iter().enumerate() {
            if h {
                found[i].push(p);
            }
        }
    }
    found
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    let first = needle[0];
    let mut at = 0;
    while let Some(i) = hay[at..].iter().position(|b| *b == first) {
        let start = at + i;
        if hay.len() - start < needle.len() {
            return false;
        }
        if &hay[start..start + needle.len()] == needle {
            return true;
        }
        at = start + 1;
    }
    false
}

/// The line for the missing `shown` (a path from `Data` on), looked for loose at `host`, named by
/// `plugins` (file names).
pub fn line(shown: &str, host: &str, plugins: &[String]) -> String {
    let named = if plugins.is_empty() {
        "no plugin the game opened names it as written (a model's own texture list, a compressed \
         record or a script may ask for it)"
            .to_owned()
    } else {
        format!("named by {}", plugins.join(", "))
    };
    format!(
        "missing asset: {shown}: no listed archive held it and there is no loose file at {host}; \
         {named}"
    )
}

/// The archive lookup's look for a loose copy of a record it holds (`00afb190`, thiscall on an
/// `Archive`: `_access` of `"Data\" + name`, the record's offset cleared when found). A
/// not-found answer under it means the archive's copy is used, not that the asset is missing.
pub const LOOSE_OVERRIDE_PROBE: u32 = 0x00af_b190;

/// [`asset`] for a not-found answer of `GetFileAttributesA` made with the engine's `call_stack`
/// (the exe addresses of the calls in progress): `None` as well when the look is the archive
/// lookup's loose-override probe ([`LOOSE_OVERRIDE_PROBE`]), whose archive holds the file.
pub fn missing_asset(game_path: &[u8], call_stack: &[u32]) -> Option<(String, Vec<u8>)> {
    if call_stack.contains(&LOOSE_OVERRIDE_PROBE) {
        return None;
    }
    asset(game_path)
}

/// The plugins the game opened, in the order it opened them.
static PLUGINS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Said by `fork_platform::note_opened` for each plugin file the game opens.
pub fn note_plugin(path: &Path) {
    let mut p = PLUGINS.lock().unwrap_or_else(|p| p.into_inner());
    if !p.iter().any(|q| q == path) {
        p.push(path.to_path_buf());
    }
}

struct Missing {
    shown: String,
    stored: Vec<u8>,
    host: String,
}

/// The missing paths seen, and the count past [`MOST_LINES`].
static SEEN: Mutex<Option<HashSet<Vec<u8>>>> = Mutex::new(None);
static NAMED: AtomicU64 = AtomicU64::new(0);
static NOT_NAMED: AtomicU64 = AtomicU64::new(0);
/// Paths handed to the thread and not printed yet: the run's end waits for them ([`drain`]).
static PENDING: AtomicU64 = AtomicU64::new(0);
/// The longest the run's end waits for the thread's last lines (a look through large plugins).
const DRAIN_LIMIT: Duration = Duration::from_secs(20);

/// Said by `files.rs` `GetFileAttributesA` when `game_path` (the game's full path) is not found,
/// with the engine's call stack; with the setting on, an asset path under `Data` that is not the
/// archive lookup's loose-override probe ([`missing_asset`]) is named once.
pub fn note_missing(game_path: &[u8], call_stack: &[u32]) {
    if !on() {
        return;
    }
    let Some((shown, stored)) = missing_asset(game_path, call_stack) else {
        return;
    };
    let new = SEEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(stored.clone());
    if !new {
        return;
    }
    if NAMED.fetch_add(1, Ordering::Relaxed) >= MOST_LINES {
        NOT_NAMED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    PENDING.fetch_add(1, Ordering::SeqCst);
    let _ = sender()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .send(Missing {
            shown,
            stored,
            host: crate::host_paths::host_path(&String::from_utf8_lossy(game_path))
                .display()
                .to_string(),
        });
}

fn sender() -> &'static Mutex<Sender<Missing>> {
    static TX: OnceLock<Mutex<Sender<Missing>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new()
            .name("nv-missing-assets".into())
            .spawn(move || worker(rx));
        crate::on_exit(exit_line);
        Mutex::new(tx)
    })
}

/// Waits until every path handed to the thread is printed, at most `limit`: true when none is
/// left. A path seen late in a run (the last place's cell) would otherwise be lost when the
/// process ends during the thread's look through the plugins (seen in game, nv-rs#1329).
pub fn drain(limit: Duration) -> bool {
    let end = std::time::Instant::now() + limit;
    while PENDING.load(Ordering::SeqCst) != 0 {
        if std::time::Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

fn exit_line() {
    if !drain(DRAIN_LIMIT) {
        eprintln!(
            "missing asset: {} paths not named: the run ended before the look through the plugins",
            PENDING.load(Ordering::SeqCst)
        );
    }
    let more = NOT_NAMED.load(Ordering::Relaxed);
    if more > 0 {
        eprintln!(
            "missing asset: {more} more missing paths not named (the first {MOST_LINES} were)"
        );
    }
}

fn worker(rx: Receiver<Missing>) {
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        loop {
            match rx.recv_timeout(GATHER) {
                Ok(m) => batch.push(m),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let plugins = PLUGINS.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let needles: Vec<Vec<u8>> = batch.iter().map(|m| m.stored.clone()).collect();
        for (m, held) in batch.iter().zip(scan(&plugins, &needles)) {
            let names: Vec<String> = held
                .iter()
                .map(|&i| {
                    plugins[i].file_name().map_or_else(
                        || plugins[i].display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    )
                })
                .collect();
            eprintln!("{}", line(&m.shown, &m.host, &names));
            PENDING.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_setting_is_off_unless_asked_for() {
        assert!(!setting(None));
        assert!(!setting(Some("off")));
        assert!(!setting(Some("")));
        assert!(setting(Some(" On ")));
        assert!(setting(Some("1")));
    }

    #[test]
    fn an_asset_under_data_gives_the_path_a_record_stores() {
        let (shown, stored) =
            asset(br"C:\Games\FalloutNV\Data\Meshes\Armor\MyMod\Hat.NIF").unwrap();
        assert_eq!(shown, r"Data\Meshes\Armor\MyMod\Hat.NIF");
        assert_eq!(stored, br"armor\mymod\hat.nif".to_vec());
        let (_, stored) = asset(br"Data\Textures\Clutter\Cup.dds").unwrap();
        assert_eq!(stored, br"clutter\cup.dds".to_vec());
        // Not an asset, or not under Data.
        assert_eq!(asset(br"C:\Games\FalloutNV\Data\MyMod.esp"), None);
        assert_eq!(asset(br"C:\Games\FalloutNV\Meshes\Hat.nif"), None);
        assert_eq!(asset(br"C:\Games\FalloutNV\Data\Meshes\Armor"), None);
    }

    /// nv-rs#1329: an archive lookup that finds a record asks `00afb190` for a loose copy; its
    /// not-found answer is no miss. The file finder's own last look (`00afe0d0` under `00afe220`)
    /// still is.
    #[test]
    fn the_archive_lookups_loose_override_probe_is_not_a_missing_asset() {
        let path = br"C:\Games\FalloutNV\Data\textures\weapons\2handrifle\sniperrifle_m.dds";
        let probe = [
            0x0086_a850,
            0x0086_cf20,
            0x0046_3070,
            0x0059_28a0,
            0x00af_6540,
            0x00af_b190,
            0x00ec_bf05,
        ];
        assert_eq!(missing_asset(path, &probe), None);
        let finder = [
            0x0086_a850,
            0x00a6_5c60,
            0x00b5_5840,
            0x00af_e0d0,
            0x00ec_bf05,
        ];
        let (shown, stored) = missing_asset(path, &finder).unwrap();
        assert_eq!(shown, r"Data\textures\weapons\2handrifle\sniperrifle_m.dds");
        assert_eq!(stored, br"weapons\2handrifle\sniperrifle_m.dds".to_vec());
        assert!(missing_asset(path, &[]).is_some());
    }

    /// nv-rs#1329: the run's end waits for the paths the thread has not printed yet.
    #[test]
    fn the_end_waits_for_the_lines_not_printed_yet() {
        assert!(drain(Duration::ZERO));
        PENDING.fetch_add(1, Ordering::SeqCst);
        assert!(!drain(Duration::from_millis(20)));
        let printer = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            PENDING.fetch_sub(1, Ordering::SeqCst);
        });
        assert!(drain(Duration::from_secs(10)));
        printer.join().unwrap();
    }

    #[test]
    fn the_scan_names_the_plugins_that_store_the_path_across_chunks_and_case() {
        let dir = std::env::temp_dir().join(format!("nv-missing-assets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, body: &[u8]| {
            let path = dir.join(name);
            std::fs::File::create(&path)
                .unwrap()
                .write_all(body)
                .unwrap();
            path
        };
        // The path straddles the first chunk's end in A.esp.
        let mut big = vec![b'x'; CHUNK - 5];
        big.extend_from_slice(b"MODL\x14\x00Armor\\MyMod\\Hat.nif\x00");
        let a = make("A.esp", &big);
        let b = make("B.esp", b"TES4....MODL Clutter\\Cup.NIF");
        let c = make("C.esm", b"nothing here");
        let plugins = vec![a, b, c, dir.join("Absent.esp")];
        let needles = vec![
            br"armor\mymod\hat.nif".to_vec(),
            br"clutter\cup.nif".to_vec(),
            br"nowhere.nif".to_vec(),
        ];
        let found = scan(&plugins, &needles);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, vec![vec![0], vec![1], vec![]]);
    }

    #[test]
    fn the_line_says_where_it_was_looked_for_and_who_names_it() {
        let l = line(
            r"Data\Meshes\Hat.nif",
            "/game/Data/Meshes/Hat.nif",
            &["MyMod.esp".into()],
        );
        assert_eq!(
            l,
            "missing asset: Data\\Meshes\\Hat.nif: no listed archive held it and there is no loose \
             file at /game/Data/Meshes/Hat.nif; named by MyMod.esp"
        );
        assert!(line("x", "y", &[]).contains("no plugin the game opened names it"));
    }
}
