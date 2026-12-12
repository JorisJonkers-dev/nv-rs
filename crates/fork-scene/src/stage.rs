// SPDX-License-Identifier: GPL-3.0-only
//! A game folder for one variant of the game's data, made of symbolic links: the installation's
//! files are never copied or written. A variant is the game's own data, or the game's data with an
//! overlay folder over its `Data` (loose files: `meshes`, `textures`, `lodsettings`, a plugin and
//! its archive). The user data (`xdg`) is a fresh folder per variant, so a run never touches the
//! player's saves or settings.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What [`stage`] made.
#[derive(Debug, PartialEq)]
pub struct Staged {
    /// The game folder to give the viewer.
    pub game: PathBuf,
    /// The `XDG_*` folders to run it with: data, config, cache, state.
    pub xdg: [PathBuf; 4],
}

/// A link to `src` at `dst`: a symbolic link; on Windows, where that needs a privilege, a copy of a file
/// when the link is refused (a folder is then an error: run with the privilege).
fn symlink(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)
    }
    #[cfg(windows)]
    {
        let (src, dst) = (src.as_ref(), dst.as_ref());
        if src.is_dir() {
            std::os::windows::fs::symlink_dir(src, dst)
        } else {
            std::os::windows::fs::symlink_file(src, dst).or_else(|_| fs::copy(src, dst).map(|_| ()))
        }
    }
}

fn link_entries(from: &Path, into: &Path, skip: &dyn Fn(&str) -> bool) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip(&name.to_string_lossy()) {
            continue;
        }
        symlink(entry.path(), into.join(&name))?;
    }
    Ok(())
}

/// Links `overlay`'s tree over `target`, a real folder: a file replaces what is there; a folder both
/// sides have is merged (made real, filled with links to what was there, then the overlay's).
pub fn merge_over(overlay: &Path, target: &Path, skip: &[String]) -> io::Result<()> {
    for entry in fs::read_dir(overlay)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&name.to_string_lossy()))
        {
            continue;
        }
        let dest = target.join(&name);
        let is_dir = entry.file_type()?.is_dir() || entry.path().is_dir();
        match fs::symlink_metadata(&dest) {
            Err(_) => symlink(entry.path(), &dest)?,
            Ok(_) if is_dir && dest.is_dir() => {
                // Make the linked folder a real one holding links to its entries, then recurse.
                let old = fs::canonicalize(&dest)?;
                fs::remove_file(&dest).or_else(|_| fs::remove_dir(&dest))?;
                fs::create_dir(&dest)?;
                link_entries(&old, &dest, &|_| false)?;
                merge_over(&entry.path(), &dest, &[])?;
            }
            Ok(_) => {
                fs::remove_file(&dest)?;
                symlink(entry.path(), &dest)?;
            }
        }
    }
    Ok(())
}

/// Makes `<dir>/game` (links to `install`, its `Data` merged with `overlay`) and `<dir>/xdg`
/// (the user data: `userdata_template`'s `Documents` copied in when given, a plugin list naming
/// `plugins` when any). `overlay_skip` names top-level entries of the overlay left out. `dir` must not exist yet.
pub fn stage(
    install: &Path,
    overlay: Option<&Path>,
    overlay_skip: &[String],
    plugins: &[String],
    userdata_template: Option<&Path>,
    dir: &Path,
) -> io::Result<Staged> {
    if dir.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} exists", dir.display()),
        ));
    }
    let empty = empty_data_files(&install.join("Data"))?;
    if !empty.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the installation {} is damaged: {} of its data files have 0 bytes ({}); have the store repair it \
                 (Steam: Verify integrity of game files) before a run",
                install.display(),
                empty.len(),
                empty.join(", ")
            ),
        ));
    }
    let game = dir.join("game");
    fs::create_dir_all(game.join("Data"))?;
    let skip = |n: &str| {
        n == "Data"
            || n.ends_with(".log")
            || matches!(n, "ConsoleHistory.txt" | "ExitData.mhd" | "Crash Logs")
    };
    link_entries(install, &game, &skip)?;
    link_entries(&install.join("Data"), &game.join("Data"), &|_| false)?;
    if let Some(overlay) = overlay {
        merge_over(overlay, &game.join("Data"), overlay_skip)?;
    }
    let xdg = ["data", "config", "cache", "state"].map(|n| dir.join("xdg").join(n));
    for x in &xdg {
        fs::create_dir_all(x)?;
    }
    let user = xdg[0].join("nv-rs").join("userdata");
    let local = user.join("AppData").join("Local").join("FalloutNV");
    fs::create_dir_all(&local)?;
    let list: String = plugins.iter().map(|p| format!("{p}\n")).collect();
    fs::write(local.join("plugins.txt"), list)?;
    if let Some(t) = userdata_template {
        copy_tree(&t.join("Documents"), &user.join("Documents"))?;
    }
    Ok(Staged { game, xdg })
}

/// The plugins and archives at the top of `data` (`.esm`, `.esp`, `.bsa`, any case) that are empty, by name,
/// sorted. None of them is valid with 0 bytes (each starts with a header), yet the engine starts without a word
/// about them: an installation with 118 truncated files stopped in frame 0 with an unmapped read at `00000028`
/// in `Tile::SetParent` (`00a087d0`, called by `InterfaceManager::Init` with the null `globals.xml` tile).
/// A missing `data` folder answers nothing here (the run reports it).
pub fn empty_data_files(data: &Path) -> io::Result<Vec<String>> {
    let mut empty = Vec::new();
    let entries = match fs::read_dir(data) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(empty),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".esm") || lower.ends_with(".esp") || lower.ends_with(".bsa")) {
            continue;
        }
        // Followed through a link: a staged folder's entries are links to the installation's.
        let meta = fs::metadata(entry.path())?;
        if meta.is_file() && meta.len() == 0 {
            empty.push(name);
        }
    }
    empty.sort();
    Ok(empty)
}

/// The user-data ini files `set_ini` edits, in order: the game reads `Fallout.ini`, then `FalloutPrefs.ini` over
/// it (the display and detail settings, such as `iMaxAnisotropy`, live in the second).
const INI_FILES: [&str; 2] = ["Fallout.ini", "FalloutPrefs.ini"];

/// Sets `key` (a name in `Fallout.ini` or `FalloutPrefs.ini`, any section) to `value` in the staged copy of the
/// user data: in each of the two files that has it, the first line `key=...` (the name compared without case)
/// is rewritten, so a key the game reads from `FalloutPrefs.ini` takes the value too. A key neither file has is
/// an error (the staged copy is the template's: change the template or use a key it has). Returns the lines it
/// replaced, each after its file's name (`FalloutPrefs.ini: iMaxAnisotropy=8`).
pub fn set_ini(staged: &Staged, key: &str, value: &str) -> io::Result<Vec<String>> {
    let dir = staged.xdg[0].join("nv-rs/userdata/Documents/My Games/FalloutNV");
    let mut replaced = Vec::new();
    let mut read = Vec::new();
    for name in INI_FILES {
        let path = dir.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
        };
        read.push(name);
        let mut done = None;
        let lines: Vec<String> = text
            .lines()
            .map(|l| {
                // A file saved with a byte order mark has it before the first line's name: compare without it
                // (and keep it in the rewritten line).
                let name = l
                    .split_once('=')
                    .map(|(k, _)| k.trim_start_matches('\u{feff}').trim());
                if done.is_none() && name.is_some_and(|k| k.eq_ignore_ascii_case(key)) {
                    done = Some(l.to_string());
                    format!(
                        "{}={value}",
                        l.split_once('=').map_or(key, |(k, _)| k.trim())
                    )
                } else {
                    l.to_string()
                }
            })
            .collect();
        if let Some(old) = done {
            let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
            fs::write(&path, lines.join(eol) + eol)?;
            replaced.push(format!("{name}: {old}"));
        }
    }
    if read.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{}: no Fallout.ini or FalloutPrefs.ini (--ini needs a --userdata template with them)",
                dir.display()
            ),
        ));
    }
    if replaced.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "--ini {key}: no line `{key}=` in {} (read: {})",
                dir.display(),
                read.join(", ")
            ),
        ));
    }
    Ok(replaced)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

// Linking folders on Windows needs a privilege a CI runner may not have: the tests run where links are free.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("fork-scene-stage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn the_installation_is_linked_not_copied_and_its_logs_are_left_out() {
        let t = tmp("link");
        let install = t.join("install");
        write(&install.join("FalloutNV.exe"), "exe");
        write(&install.join("Data/FalloutNV.esm"), "esm");
        write(&install.join("Data/lodsettings/a.dlodsettings"), "orig");
        write(&install.join("falloutnv.log"), "log");
        let s = stage(&install, None, &[], &[], None, &t.join("v")).unwrap();
        assert_eq!(
            fs::read_to_string(s.game.join("FalloutNV.exe")).unwrap(),
            "exe"
        );
        assert_eq!(
            fs::read_to_string(s.game.join("Data/FalloutNV.esm")).unwrap(),
            "esm"
        );
        assert!(fs::symlink_metadata(s.game.join("Data/FalloutNV.esm"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!s.game.join("falloutnv.log").exists());
        assert_eq!(
            fs::read_to_string(s.game.join("Data/lodsettings/a.dlodsettings")).unwrap(),
            "orig"
        );
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn an_overlay_adds_files_and_wins_where_it_meets_the_installations_own() {
        let t = tmp("overlay");
        let install = t.join("install");
        write(&install.join("Data/lodsettings/a.dlodsettings"), "orig");
        write(&install.join("Data/lodsettings/keep.txt"), "keep");
        write(&install.join("Data/FalloutNV.esm"), "esm");
        let overlay = t.join("overlay");
        write(&overlay.join("lodsettings/a.dlodsettings"), "new");
        write(&overlay.join("meshes/landscape/lod/x.nif"), "nif");
        let s = stage(
            &install,
            Some(&overlay),
            &[],
            &["Lod.esp".into()],
            None,
            &t.join("v"),
        )
        .unwrap();
        let d = s.game.join("Data");
        assert_eq!(
            fs::read_to_string(d.join("lodsettings/a.dlodsettings")).unwrap(),
            "new"
        );
        assert_eq!(
            fs::read_to_string(d.join("lodsettings/keep.txt")).unwrap(),
            "keep"
        );
        assert_eq!(
            fs::read_to_string(d.join("meshes/landscape/lod/x.nif")).unwrap(),
            "nif"
        );
        // The installation's file is untouched.
        assert_eq!(
            fs::read_to_string(install.join("Data/lodsettings/a.dlodsettings")).unwrap(),
            "orig"
        );
        let list = s.xdg[0].join("nv-rs/userdata/AppData/Local/FalloutNV/plugins.txt");
        assert_eq!(fs::read_to_string(list).unwrap(), "Lod.esp\n");
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn skipped_overlay_entries_are_left_out() {
        let t = tmp("skip");
        let install = t.join("install");
        write(&install.join("Data/FalloutNV.esm"), "esm");
        let overlay = t.join("overlay");
        write(&overlay.join("meshes/a.nif"), "nif");
        write(&overlay.join("Extra.esm"), "x");
        let s = stage(
            &install,
            Some(&overlay),
            &["Meshes".into()],
            &[],
            None,
            &t.join("v"),
        )
        .unwrap();
        assert!(!s.game.join("Data/meshes").exists());
        assert_eq!(
            fs::read_to_string(s.game.join("Data/Extra.esm")).unwrap(),
            "x"
        );
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn the_user_data_template_is_copied_and_an_existing_folder_is_refused() {
        let t = tmp("user");
        let install = t.join("install");
        write(&install.join("Data/FalloutNV.esm"), "esm");
        let template = t.join("tpl");
        write(&template.join("Documents/My Games/x.ini"), "ini");
        let v = t.join("v");
        let s = stage(&install, None, &[], &[], Some(&template), &v).unwrap();
        assert_eq!(
            fs::read_to_string(s.xdg[0].join("nv-rs/userdata/Documents/My Games/x.ini")).unwrap(),
            "ini"
        );
        assert!(stage(&install, None, &[], &[], None, &v).is_err());
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn an_ini_value_is_set_in_the_staged_copy_only() {
        let t = tmp("ini");
        let install = t.join("install");
        fs::create_dir_all(install.join("Data")).unwrap();
        let template = t.join("tpl");
        let docs = template.join("Documents/My Games/FalloutNV");
        fs::create_dir_all(&docs).unwrap();
        fs::write(
            docs.join("Fallout.ini"),
            "[General]\r\nuGridsToLoad=5\r\nbFoo=1\r\n",
        )
        .unwrap();
        let s = stage(&install, None, &[], &[], Some(&template), &t.join("v")).unwrap();
        assert_eq!(
            set_ini(&s, "ugridstoload", "9").unwrap(),
            ["Fallout.ini: uGridsToLoad=5"]
        );
        let staged = s.xdg[0].join("nv-rs/userdata/Documents/My Games/FalloutNV/Fallout.ini");
        assert_eq!(
            fs::read_to_string(staged).unwrap(),
            "[General]\r\nuGridsToLoad=9\r\nbFoo=1\r\n"
        );
        assert!(fs::read_to_string(docs.join("Fallout.ini"))
            .unwrap()
            .contains("uGridsToLoad=5"));
        assert!(set_ini(&s, "iNothing", "1").is_err());
    }

    #[test]
    fn an_ini_value_reaches_the_prefs_file_the_game_reads_it_from() {
        // `iMaxAnisotropy` and the other display settings are read from FalloutPrefs.ini, over Fallout.ini: an
        // `--ini` that rewrote Fallout.ini only did nothing for them.
        let t = tmp("prefs");
        let install = t.join("install");
        fs::create_dir_all(install.join("Data")).unwrap();
        let template = t.join("tpl");
        let docs = template.join("Documents/My Games/FalloutNV");
        fs::create_dir_all(&docs).unwrap();
        fs::write(
            docs.join("Fallout.ini"),
            "[Display]\niMaxAnisotropy=8\nuGridsToLoad=5\n",
        )
        .unwrap();
        fs::write(
            docs.join("FalloutPrefs.ini"),
            "[Display]\r\niMaxAnisotropy=8\r\nbFull Screen=1\r\n",
        )
        .unwrap();
        let s = stage(&install, None, &[], &[], Some(&template), &t.join("v")).unwrap();
        let staged = s.xdg[0].join("nv-rs/userdata/Documents/My Games/FalloutNV");
        assert_eq!(
            set_ini(&s, "imaxanisotropy", "1").unwrap(),
            [
                "Fallout.ini: iMaxAnisotropy=8",
                "FalloutPrefs.ini: iMaxAnisotropy=8"
            ]
        );
        assert_eq!(
            fs::read_to_string(staged.join("FalloutPrefs.ini")).unwrap(),
            "[Display]\r\niMaxAnisotropy=1\r\nbFull Screen=1\r\n"
        );
        assert!(fs::read_to_string(staged.join("Fallout.ini"))
            .unwrap()
            .contains("iMaxAnisotropy=1"));
        // A key only one file has is set there; the other file is left as it was.
        assert_eq!(
            set_ini(&s, "bFull Screen", "0").unwrap(),
            ["FalloutPrefs.ini: bFull Screen=1"]
        );
        assert!(!fs::read_to_string(staged.join("Fallout.ini"))
            .unwrap()
            .contains("Full Screen"));
        assert!(fs::read_to_string(docs.join("FalloutPrefs.ini"))
            .unwrap()
            .contains("iMaxAnisotropy=8"));
        assert!(set_ini(&s, "iNothing", "1").is_err());
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn a_key_on_the_first_line_after_a_byte_order_mark_is_found_and_the_mark_kept() {
        let t = tmp("bom");
        let install = t.join("install");
        fs::create_dir_all(install.join("Data")).unwrap();
        let template = t.join("tpl");
        let docs = template.join("Documents/My Games/FalloutNV");
        fs::create_dir_all(&docs).unwrap();
        fs::write(
            docs.join("FalloutPrefs.ini"),
            "\u{feff}iMaxAnisotropy=8\n[Display]\n",
        )
        .unwrap();
        let s = stage(&install, None, &[], &[], Some(&template), &t.join("v")).unwrap();
        assert_eq!(
            set_ini(&s, "iMaxAnisotropy", "1").unwrap(),
            ["FalloutPrefs.ini: \u{feff}iMaxAnisotropy=8"]
        );
        let staged = s.xdg[0].join("nv-rs/userdata/Documents/My Games/FalloutNV");
        assert_eq!(
            fs::read_to_string(staged.join("FalloutPrefs.ini")).unwrap(),
            "\u{feff}iMaxAnisotropy=1\n[Display]\n"
        );
        // Only FalloutPrefs.ini is there: the error for a missing key names the file that was read.
        let e = set_ini(&s, "iNothing", "1").unwrap_err().to_string();
        assert!(e.contains("read: FalloutPrefs.ini"), "{e}");
        fs::remove_dir_all(&t).unwrap();
    }
}

// No links: these run on every system.
#[cfg(test)]
mod damaged_tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("fork-scene-damaged-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Data")).unwrap();
        d
    }

    #[test]
    fn empty_plugins_and_archives_are_named_and_other_empty_files_are_not() {
        let t = tmp("names");
        let data = t.join("Data");
        fs::write(data.join("FalloutNV.esm"), "").unwrap();
        fs::write(data.join("Fallout - Misc.bsa"), "").unwrap();
        fs::write(data.join("Mod.ESP"), "").unwrap();
        fs::write(data.join("Update.bsa"), "BSA").unwrap();
        // A `.nam` file is empty in a sound installation, and folders are not files.
        fs::write(data.join("DEADMONEY.NAM"), "").unwrap();
        fs::create_dir_all(data.join("x.bsa")).unwrap();
        assert_eq!(
            empty_data_files(&data).unwrap(),
            ["Fallout - Misc.bsa", "FalloutNV.esm", "Mod.ESP"]
        );
        assert!(empty_data_files(&t.join("none")).unwrap().is_empty());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_damaged_installation_is_refused_before_anything_is_staged() {
        let t = tmp("refuse");
        fs::write(t.join("FalloutNV.exe"), "exe").unwrap();
        fs::write(t.join("Data/FalloutNV.esm"), "").unwrap();
        let dir = t.join("v");
        let err = stage(&t, None, &[], &[], None, &dir).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("FalloutNV.esm"), "{err}");
        assert!(err.to_string().contains("Verify integrity"), "{err}");
        assert!(!dir.exists());
        let _ = fs::remove_dir_all(&t);
    }
}
