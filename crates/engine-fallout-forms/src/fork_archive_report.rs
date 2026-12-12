//! Fork: the archives' state said once at the start of the run (docs/MODS.md, "Archives" and
//! "Loose files and archive invalidation"). The shipped game says nothing about which archives it
//! opened, in which order they win, or whether its invalidation file did anything, so a mod whose
//! loose files or archive "do not show" gives the player nothing to look at. No behaviour change:
//! the lines are read from the state the archive manager left, after the data handler opened the
//! plugins' archives (`fn_00463070`'s step 3), whichever translation of the archive manager ran
//! (`engine-bs` or the typed `archives` family): one hook, in the one caller.
//!
//! - The invalidation: `bInvalidateOlderFiles` (the byte `011acdf9` `SetInvalidation` `00af4490`
//!   keeps), the file's name (`011f8158`) and how many file and folder lines it gave (the hash
//!   arrays `LoadInvalidationFile` `00af5ab0` fills, `011f8168` and `011f816c`). One entry from a
//!   file is also what a file of several lines ending in bare line feeds gives (the game ends a
//!   line only at a carriage return), so that count gets a hint.
//! - Each listed archive, in the list's order (`011f8160`; every lookup walks it from the front
//!   and the first archive holding the file wins), with the rank `OpenArchive` (`00af4be0`) gave
//!   its name and whether a loose file under `Data` wins over its copy: with the invalidation on,
//!   always for an archive with folder and file names (`CheckInvalidateFile` `00afb190`), only
//!   when newer for one without (`00afad00`); with it off, never.

use engine_core::Engine;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether archives open at all (`bUseArchives`, `011acdf8`) and whether the invalidation applies
/// (`bInvalidateOlderFiles`, `011acdf9`), both bytes `00af43a0` and `00af4490` keep.
const ARCHIVES_ON: u32 = 0x011a_cdf8;
const INVALIDATION_ON: u32 = 0x011a_cdf9;
/// The invalidation file's name (a copy, `011f8158`).
const INVALIDATION_FILE: u32 = 0x011f_8158;
/// The hash arrays the invalidation file fills: file names (`011f8168`) and folders (`011f816c`),
/// made when the first line of each kind is read; the count at +8.
const FILE_HASHES: u32 = 0x011f_8168;
const DIRECTORY_HASHES: u32 = 0x011f_816c;
const ARRAY_COUNT: u32 = 8;
/// The archive list (`011f8160`): nodes of `(archive, next)`.
const ARCHIVE_LIST: u32 = 0x011f_8160;
/// An `Archive`'s path (`BSFile::pFileName`, +0x44, 260 characters) and its header's `oFlags`
/// (+0x16c; bit 0 folder names stored, bit 1 file names stored).
const ARCHIVE_PATH: u32 = 0x44;
const PATH_LEN: u32 = 260;
const HEADER_FLAGS: u32 = 0x16c;
const NAMES_STORED: u32 = 3;
/// The most archives listed (the walk reads a list in guest memory; bounded whatever it finds).
const MOST_ARCHIVES: usize = 4096;

/// The word at `addr`, or `None` when any of its bytes is unmapped.
fn word(e: &Engine, addr: u32) -> Option<u32> {
    let last = addr.checked_add(3)?;
    (e.mem.is_mapped(addr) && e.mem.is_mapped(last)).then(|| e.mem.u32(addr))
}

fn byte(e: &Engine, addr: u32) -> Option<u8> {
    e.mem.is_mapped(addr).then(|| e.mem.u8(addr))
}

/// The zero-ended text at `addr`, at most `len` bytes.
fn text(e: &Engine, addr: u32, len: u32) -> Option<String> {
    let mut bytes = Vec::new();
    for at in addr..addr.checked_add(len)? {
        match byte(e, at)? {
            0 => return Some(String::from_utf8_lossy(&bytes).into_owned()),
            b => bytes.push(b),
        }
    }
    None
}

/// The rank `OpenArchive` (`00af4be0`) gives an archive by its name (case-sensitive substrings),
/// as words: 0 `Fallo` (the base game's, listed last), 1 `DeadM`, 2 `Hones`, 3 `Lones`, 4 `OldWo`,
/// 5 `Updat`, 6 anything else ("Loading a user created or misnamed BSA").
pub fn rank(name: &str) -> (u8, &'static str) {
    const RANKS: [(&str, &str); 6] = [
        ("Fallo", "the base game's"),
        ("DeadM", "Dead Money's"),
        ("Hones", "Honest Hearts'"),
        ("Lones", "Lonesome Road's"),
        ("OldWo", "Old World Blues'"),
        ("Updat", "the update's"),
    ];
    // The whole name as the game opened it (the list keeps the path it passed).
    RANKS
        .iter()
        .zip(0u8..)
        .find(|((key, _), _)| name.contains(key))
        .map_or((6, "a mod's"), |((_, what), r)| (r, *what))
}

/// The official plugins' file names (`esm::load_order::OFFICIAL_FILES`), which the host gives at
/// its start ([`set_official_plugins`]); none until then.
static OFFICIAL: std::sync::OnceLock<&'static [&'static str]> = std::sync::OnceLock::new();

/// The official plugins' file names the archive lines label the add-on packs by (the first call
/// wins).
pub fn set_official_plugins(names: &'static [&'static str]) {
    let _ = OFFICIAL.set(names);
}

/// What an archive holds, for its line: the rank's owner ([`rank`]) when the game ranks it, else
/// the official plugin whose archive it is, when its name is that plugin's (`<plugin> - *.bsa` or
/// `<plugin>.bsa`, the names the official packs ship; [`set_official_plugins`], without case):
/// the Courier's Stash packs and Gun Runners' Arsenal rank as "user created" in the game but are
/// not a mod's. Else "a mod's".
pub fn owner(path: &str) -> String {
    let (rank, what) = rank(path);
    if rank != 6 {
        return what.to_owned();
    }
    let file = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    OFFICIAL
        .get()
        .copied()
        .unwrap_or_default()
        .iter()
        .find(|plugin| {
            let stem = plugin
                .rsplit_once('.')
                .map_or(**plugin, |(s, _)| s)
                .to_ascii_lowercase();
            file.strip_prefix(&stem)
                .is_some_and(|rest| rest.starts_with(" - ") || rest == ".bsa")
        })
        .map_or_else(
            || what.to_owned(),
            |plugin| format!("the official {plugin}'s"),
        )
}

/// What the archive manager's state says, as read by [`read`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archives {
    pub archives_on: bool,
    pub invalidation_on: bool,
    /// The invalidation file's name, when one is set.
    pub invalidation_file: Option<String>,
    /// The file and folder entries it gave.
    pub file_lines: u32,
    pub folder_lines: u32,
    /// The listed archives in lookup order: path, and whether it stores folder and file names.
    pub listed: Vec<(String, bool)>,
}

/// Reads the archive manager's state ([`Archives`]); unmapped state reads as empty.
pub fn read(e: &Engine) -> Archives {
    let count = |array: u32| {
        word(e, array)
            .filter(|&a| a != 0)
            .and_then(|a| word(e, a + ARRAY_COUNT))
            .unwrap_or(0)
    };
    let mut listed = Vec::new();
    let mut node = word(e, ARCHIVE_LIST).unwrap_or(0);
    while node != 0 && listed.len() < MOST_ARCHIVES {
        let (Some(archive), Some(next)) = (word(e, node), word(e, node.wrapping_add(4))) else {
            break;
        };
        if archive != 0 {
            let path = text(e, archive.wrapping_add(ARCHIVE_PATH), PATH_LEN)
                .unwrap_or_else(|| format!("(archive {archive:08x})"));
            let named = word(e, archive.wrapping_add(HEADER_FLAGS))
                .is_some_and(|f| f & NAMES_STORED == NAMES_STORED);
            listed.push((path, named));
        }
        node = next;
    }
    Archives {
        archives_on: byte(e, ARCHIVES_ON).is_some_and(|b| b != 0),
        invalidation_on: byte(e, INVALIDATION_ON).is_some_and(|b| b != 0),
        invalidation_file: word(e, INVALIDATION_FILE)
            .filter(|&p| p != 0)
            .and_then(|p| text(e, p, PATH_LEN))
            .filter(|t| !t.is_empty()),
        file_lines: count(FILE_HASHES),
        folder_lines: count(DIRECTORY_HASHES),
        listed,
    }
}

/// The lines [`report`] says for `a`.
pub fn lines(a: &Archives) -> Vec<String> {
    let mut out = Vec::new();
    if !a.archives_on {
        out.push(
            "archives: bUseArchives is 0: no archive is opened, every file is read loose from Data"
                .to_owned(),
        );
    }
    let name = a.invalidation_file.as_deref().unwrap_or("(none)");
    if a.invalidation_on {
        let entries = a.file_lines + a.folder_lines;
        let mut line = format!(
            "archives: bInvalidateOlderFiles is 1: a loose file under Data wins over an archive's \
             copy; invalidation file {name}: "
        );
        if entries == 0 {
            line.push_str("not found or no entries (not needed: loose files win anyway)");
        } else {
            line.push_str(&format!(
                "{} file and {} folder entries",
                a.file_lines, a.folder_lines
            ));
            if entries == 1 {
                line.push_str(
                    " (if it has more lines, they end in bare line feeds: the game ends a line \
                     only at a carriage return, so save it with Windows line ends)",
                );
            }
        }
        out.push(line);
    } else {
        out.push(format!(
            "archives: bInvalidateOlderFiles is 0: an archive's copy wins over a loose file under \
             Data, and the invalidation file {name} is not used"
        ));
    }
    let n = a.listed.len();
    for (i, (path, named)) in a.listed.iter().enumerate() {
        let what = owner(path);
        let loose = match (a.invalidation_on, named) {
            (true, true) => "a loose file wins over its copy",
            (true, false) => {
                "no folder or file names: a loose file wins only when newer than the archive"
            }
            (false, _) => "its copy wins over a loose file",
        };
        let order = if i + 1 == n {
            "looked in last".to_owned()
        } else {
            format!("wins over the {} after it", n - i - 1)
        };
        out.push(format!(
            "archives: {}/{n} {path} ({what}; {order}; {loose})",
            i + 1
        ));
    }
    out
}

/// Says [`lines`] once a run (`fn_00463070`, after the plugins' archives opened).
pub fn report(e: &Engine) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    for line in lines(&read(e)) {
        eprintln!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine with the archive manager's globals mapped and `archives` listed (path, flags).
    fn world(archives: &[(&str, u32)], invalidation: Option<(&str, u32, u32)>) -> Engine {
        let mut e = Engine::new();
        for page in [ARCHIVES_ON, INVALIDATION_FILE] {
            e.mem.map(page & !0xfff, 0x1000);
        }
        e.mem.set_u8(ARCHIVES_ON, 1);
        let mut next = 0;
        for (path, flags) in archives.iter().rev() {
            let archive = e.mem.alloc(0x1d0);
            for (i, b) in path.bytes().chain([0]).enumerate() {
                e.mem.set_u8(archive + ARCHIVE_PATH + i as u32, b);
            }
            e.mem.set_u32(archive + HEADER_FLAGS, *flags);
            let node = e.mem.alloc(8);
            e.mem.set_u32(node, archive);
            e.mem.set_u32(node + 4, next);
            next = node;
        }
        e.mem.set_u32(ARCHIVE_LIST, next);
        if let Some((name, files, folders)) = invalidation {
            e.mem.set_u8(INVALIDATION_ON, 1);
            let text = e.mem.alloc(64);
            for (i, b) in name.bytes().chain([0]).enumerate() {
                e.mem.set_u8(text + i as u32, b);
            }
            e.mem.set_u32(INVALIDATION_FILE, text);
            for (array, n) in [(FILE_HASHES, files), (DIRECTORY_HASHES, folders)] {
                if n != 0 {
                    let a = e.mem.alloc(0x10);
                    e.mem.set_u32(a + ARRAY_COUNT, n);
                    e.mem.set_u32(array, a);
                }
            }
        }
        e
    }

    #[test]
    fn each_archive_is_said_in_lookup_order_with_its_rank_and_the_loose_files_rule() {
        let e = world(
            &[
                ("Data\\MyMod.bsa", 3),
                ("Data\\Update.bsa", 3),
                ("Data\\Fallout - Meshes.bsa", 3),
                ("Data\\Old.bsa", 0),
            ],
            Some(("ArchiveInvalidation.txt", 3, 2)),
        );
        let lines = lines(&read(&e));
        assert_eq!(lines.len(), 5, "{lines:#?}");
        assert!(lines[0].contains("bInvalidateOlderFiles is 1"));
        assert!(lines[0].contains("ArchiveInvalidation.txt: 3 file and 2 folder entries"));
        assert!(!lines[0].contains("bare line feeds"));
        assert_eq!(
            lines[1],
            "archives: 1/4 Data\\MyMod.bsa (a mod's; wins over the 3 after it; a loose file wins \
             over its copy)"
        );
        assert!(lines[2].contains("2/4 Data\\Update.bsa (the update's;"));
        assert!(lines[3].contains("(the base game's; wins over the 1 after it;"));
        assert!(lines[4]
            .contains("4/4 Data\\Old.bsa (a mod's; looked in last; no folder or file names"));
    }

    #[test]
    fn one_invalidation_entry_hints_at_bare_line_feeds_and_none_says_so() {
        let e = world(&[], Some(("ArchiveInvalidation.txt", 0, 1)));
        let said = lines(&read(&e));
        assert!(said[0].contains("bare line feeds"), "{said:?}");
        let e = world(&[], Some(("ArchiveInvalidation.txt", 0, 0)));
        assert!(lines(&read(&e))[0].contains("not found or no entries"));
    }

    #[test]
    fn with_the_invalidation_off_the_archives_win_and_archives_off_is_said() {
        let e = world(&[("Data\\MyMod.bsa", 3)], None);
        e.mem.set_u8(ARCHIVES_ON, 0);
        let said = lines(&read(&e));
        assert!(said[0].contains("bUseArchives is 0"), "{said:?}");
        assert!(said[1].contains("bInvalidateOlderFiles is 0"));
        assert!(said[2].ends_with("its copy wins over a loose file)"));
    }

    /// The official add-on packs rank as user archives in the game, but their line names their
    /// plugin, not "a mod's"; a mod's archive and the base game's keep their labels.
    #[test]
    fn official_add_on_packs_are_named_not_called_a_mods() {
        // The host's list (`esm::load_order::OFFICIAL_FILES`), as it gives it at its start.
        set_official_plugins(&[
            "FalloutNV.esm",
            "DeadMoney.esm",
            "GunRunnersArsenal.esm",
            "ClassicPack.esm",
            "MercenaryPack.esm",
            "TribalPack.esm",
            "CaravanPack.esm",
        ]);
        assert_eq!(
            owner("Data\\GunRunnersArsenal - Main.bsa"),
            "the official GunRunnersArsenal.esm's"
        );
        assert_eq!(
            owner("Data\\CaravanPack - Main.bsa"),
            "the official CaravanPack.esm's"
        );
        assert_eq!(
            owner("data/tribalpack.bsa"),
            "the official TribalPack.esm's"
        );
        assert_eq!(owner("Data\\DeadMoney - Main.bsa"), "Dead Money's");
        assert_eq!(owner("Data\\Fallout - Meshes.bsa"), "the base game's");
        assert_eq!(owner("Data\\ClassicPackMod - Main.bsa"), "a mod's");
        assert_eq!(owner("Data\\MyMod.bsa"), "a mod's");
        let e = world(&[("Data\\MercenaryPack - Main.bsa", 3)], None);
        assert!(lines(&read(&e))[1].contains("(the official MercenaryPack.esm's; looked in last;"));
    }

    #[test]
    fn the_rank_is_open_archives_by_name() {
        assert_eq!(rank("Data\\Fallout - Textures2.bsa").0, 0);
        assert_eq!(rank("Data\\DeadMoney - Main.bsa").0, 1);
        assert_eq!(rank("Data\\OldWorldBlues - Main.bsa").0, 4);
        assert_eq!(rank("Data\\Update.bsa").0, 5);
        // Case-sensitive, as the game's `strstr`: a lower-case name is a mod's.
        assert_eq!(rank("Data\\fallout - meshes.bsa").0, 6);
    }
}
