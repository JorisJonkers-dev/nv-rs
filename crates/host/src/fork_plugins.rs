// SPDX-License-Identifier: GPL-3.0-only
//! Plugin DLLs of the mods, loaded when `NV_PLUGIN_DLLS` is on (off by default; ADR-0018): the
//! `.dll` files of `Data\NVSE\Plugins`, read through the mod-files seam as the built-ins read their
//! settings, in xNVSE's order (by file name without case). A DLL is loaded only for a plugin the
//! engine does not carry (built in, has the fix, not needed: `plugin_host::verdicts::decide`), or
//! one the player picks (`NV_PLUGIN_PICK`); a DLL the player turns off (`NV_PLUGIN_SKIP`) never.

use engine_core::prelude::*;

pub const ENV: &str = "NV_PLUGIN_DLLS";
/// A folder of the user's own copies of the Microsoft C++ runtime DLLs the plugins import
/// (`msvcp140.dll`): each `.dll` in it is mapped before the plugins, like any other DLL.
/// Nothing of Microsoft's is shipped with the engine.
pub const RUNTIME_ENV: &str = "NV_PLUGIN_RUNTIME";
/// The user's own unpacked `FalloutNV.exe` (1.4.0.525), whose code bytes a plugin that checks
/// what it patches then reads (the Steam executable's code is encrypted and is refused).
pub const CODE_ENV: &str = "NV_PLUGIN_CODE";
/// Where the verdicts of the plugin DLLs are written (`mod-support.json`, for raul).
pub const VERDICTS_ENV: &str = "NV_PLUGIN_VERDICTS";
const FOLDER: &[u8] = b"Data\\NVSE\\Plugins";

/// DLLs the player picks although the engine carries their plugin: file names, comma separated,
/// without case (raul writes it from the Profile's choice).
pub const PICK_ENV: &str = "NV_PLUGIN_PICK";
/// DLLs the player turns off: never loaded, whatever the engine carries.
pub const SKIP_ENV: &str = "NV_PLUGIN_SKIP";

/// The player's choice, from [`PICK_ENV`] and [`SKIP_ENV`].
pub fn choice_from_env() -> plugin_host::verdicts::Choice {
    plugin_host::verdicts::Choice::parse(
        std::env::var(PICK_ENV).ok().as_deref(),
        std::env::var(SKIP_ENV).ok().as_deref(),
    )
}

/// kNVSE's DLL, which the engine carries only while its built-in answers "installed" (the row
/// `NV_KNVSE_INSTALLED`, `crates/knvse`).
pub const KNVSE_DLL: &str = "kNVSE.dll";

/// The player's choice ([`choice_from_env`]) with the run's built-ins that are off: while kNVSE
/// answers "not installed", its DLL is a plugin with no built-in counterpart (nv-rs#1336). Read
/// after the extenders installed.
pub fn choice_for(e: &mut Engine) -> plugin_host::verdicts::Choice {
    let choice = choice_from_env();
    if knvse::answers_installed(e) {
        choice
    } else {
        choice.with_built_in_off(KNVSE_DLL)
    }
}

/// The one start line on the kNVSE the player gets (`built_in`: it answers "installed"; `dll`: the
/// data folder's `NVSE\Plugins` holds `kNVSE.dll`; `loader`: `NV_PLUGIN_DLLS` is on).
pub fn knvse_line(built_in: bool, dll: bool, loader: bool) -> String {
    let what = match (built_in, dll, loader) {
        (true, true, _) => "built in (row NV_KNVSE_INSTALLED); kNVSE.dll is not loaded".to_string(),
        (true, false, _) => "built in (row NV_KNVSE_INSTALLED)".to_string(),
        (false, true, true) => format!(
            "the built-in is off (row NV_KNVSE_INSTALLED), so kNVSE.dll goes to the plugin loader ({ENV}) as any plugin: its line says whether it loaded"
        ),
        (false, true, false) => format!(
            "none: the built-in is off (row NV_KNVSE_INSTALLED) and plugin DLLs are off ({ENV}), so kNVSE.dll is not loaded and its commands are missing"
        ),
        (false, false, _) => "none: the built-in is off (row NV_KNVSE_INSTALLED) and there is no kNVSE.dll".to_string(),
    };
    format!("kNVSE: {what}")
}

/// [`knvse_line`] for this engine, with the mod-support report told the same answer.
fn knvse_start(e: &mut Engine, loader: bool) -> String {
    let built_in = knvse::answers_installed(e);
    let dll = dll_names(e)
        .iter()
        .any(|n| n.eq_ignore_ascii_case(KNVSE_DLL));
    fork_log::support::set_answer(
        KNVSE_DLL,
        if built_in {
            fork_log::support::Answer::BuiltIn
        } else {
            fork_log::support::Answer::None
        },
        if built_in {
            "kNVSE: built in (row NV_KNVSE_INSTALLED)"
        } else {
            "the built-in kNVSE is off (row NV_KNVSE_INSTALLED)"
        },
    );
    knvse_line(built_in, dll, loader)
}

/// What the loader does with each DLL of `files`: the files to load, in the given order, and a
/// log line for each one it leaves out.
pub fn plan(
    files: &[String],
    choice: &plugin_host::verdicts::Choice,
) -> (Vec<String>, Vec<String>) {
    use plugin_host::verdicts::{decide, Class, Decision};
    let mut load = Vec::new();
    let mut lines = Vec::new();
    for file in files {
        match decide(file, choice) {
            Decision::Load => load.push(file.clone()),
            Decision::Picked(_) => {
                lines.push(format!(
                    "plugin DLLs: {file}: picked by the player ({PICK_ENV}) over the engine's own answer"
                ));
                load.push(file.clone());
            }
            Decision::Carried(c) => lines.push(format!(
                "plugin DLLs: {file}: not loaded, {}",
                match c {
                    Class::BuiltIn => "the engine has it built in",
                    Class::EngineHasFix => "the engine already has the fix",
                    _ => "the engine does not need it",
                }
            )),
            Decision::Skipped => lines.push(format!(
                "plugin DLLs: {file}: not loaded, the player turned it off ({SKIP_ENV})"
            )),
        }
    }
    (load, lines)
}

/// The folder's DLL names, by file name without case.
fn dll_names(e: &Engine) -> Vec<String> {
    let mut files: Vec<String> = engine_core::mod_files::list(e, FOLDER)
        .into_iter()
        .filter(|f| !f.is_folder)
        .map(|f| String::from_utf8_lossy(&f.name).into_owned())
        .filter(|n| n.to_ascii_lowercase().ends_with(".dll"))
        .collect();
    files.sort_by_key(|n| n.to_ascii_lowercase());
    files
}

/// Writes the verdict of every plugin DLL of the folder (what the engine does with it and why)
/// to `path` as JSON, whether or not the loader is on: a plugin the engine builds in or has the
/// fix for needs no run. Returns the line for the log.
pub fn write_verdicts(e: &mut Engine, path: &str) -> String {
    let names = dll_names(e);
    let choice = choice_for(e);
    let v = plugin_host::verdicts::verdicts_with(e, &names, &choice);
    match std::fs::write(path, plugin_host::verdicts::to_json(&v)) {
        Ok(()) => format!("plugin DLLs: {} verdict(s) written to {path}", v.len()),
        Err(err) => format!("plugin DLLs: verdicts not written to {path}: {err}"),
    }
}

/// Switches the loader on when the variable says so and loads the folder's DLLs. Returns the lines
/// for the log: first the one on the kNVSE the player gets ([`knvse_line`]), in every run.
pub fn load_all(e: &mut Engine, var: Option<&str>) -> Vec<String> {
    let mut lines = vec![knvse_start(e, plugin_host::wanted(var))];
    lines.extend(load_with(
        e,
        var,
        std::env::var(RUNTIME_ENV).ok().as_deref(),
    ));
    lines
}

/// The runtime DLLs of `dir`, mapped: one line for each.
pub fn load_runtime(e: &mut Engine, dir: &str) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return vec![format!("plugin DLLs: runtime folder {dir} cannot be read")];
    };
    let mut files: Vec<_> = read
        .flatten()
        .filter(|f| {
            f.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".dll")
        })
        .collect();
    files.sort_by_key(|f| f.file_name().to_ascii_lowercase());
    let mut lines = Vec::new();
    for f in files {
        let name = f.file_name().to_string_lossy().into_owned();
        match std::fs::read(f.path()) {
            Ok(bytes) => match plugin_host::supply_runtime(e, &name, &bytes) {
                Ok(()) => lines.push(format!("plugin DLLs: runtime {name}: mapped")),
                Err(err) => lines.push(format!("plugin DLLs: runtime {name}: not mapped: {err:?}")),
            },
            Err(err) => lines.push(format!(
                "plugin DLLs: runtime {name}: cannot be read: {err}"
            )),
        }
    }
    lines
}

/// [`load_all`] with the runtime folder given.
pub fn load_with(e: &mut Engine, var: Option<&str>, runtime: Option<&str>) -> Vec<String> {
    if !plugin_host::wanted(var) {
        return Vec::new();
    }
    plugin_host::set_enabled(e, true);
    let files = dll_names(e);
    let mut lines = vec![format!(
        "plugin DLLs: on ({ENV}), {} in Data\\NVSE\\Plugins",
        files.len()
    )];
    if let Some(dir) = runtime.filter(|d| !d.is_empty()) {
        lines.extend(load_runtime(e, dir));
    }
    if let Some(path) = std::env::var(CODE_ENV).ok().filter(|p| !p.is_empty()) {
        lines.push(match std::fs::read(&path) {
            Ok(b) => match plugin_host::supply_code_from_exe(e, &b) {
                Ok(n) => format!("plugin DLLs: the game's code supplied from {path}: {n} bytes"),
                Err(why) => format!("plugin DLLs: the game's code not supplied from {path}: {why}"),
            },
            Err(err) => format!("plugin DLLs: {path} cannot be read: {err}"),
        });
    }
    let choice = choice_for(e);
    let (wanted, left_out) = plan(&files, &choice);
    lines.extend(left_out);
    let mut todo: Vec<(String, Vec<u8>)> = Vec::new();
    for file in wanted {
        let mut path = FOLDER.to_vec();
        path.push(b'\\');
        path.extend_from_slice(file.as_bytes());
        match engine_core::mod_files::read(e, &path) {
            Some(bytes) => todo.push((file, bytes)),
            None => lines.push(format!("plugin DLLs: {file}: cannot be read")),
        }
    }
    // As xNVSE does: every DLL mapped, then each queried, then each loaded.
    let results = plugin_host::load_many(e, &todo);
    for ((file, _), r) in todo.iter().zip(results) {
        match r {
            Ok(i) => {
                let p = &plugin_host::plugins_loaded(e)[i];
                lines.push(format!(
                    "plugin DLLs: {file}: loaded as \"{}\" version {}, {} command(s)",
                    p.name,
                    p.version,
                    p.commands.len()
                ));
            }
            Err(err) => lines.push(format!("plugin DLLs: {file}: not loaded: {err:?}")),
        }
    }
    lines.extend(
        plugin_host::reports(e)
            .into_iter()
            .map(|l| format!("plugin DLLs: {l}")),
    );
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    use plugin_host::verdicts::Choice;

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_dll_the_engine_carries_is_not_loaded_without_case() {
        let all = files(&[
            "JIP_NVSE.dll",
            "kNVSE.dll",
            "EngineOptimizations.dll",
            "NVTF.dll",
            "MCM.dll",
            "VATSLagFix.dll",
            "CrashLogger.dll",
            "AnhNVSE.dll",
            "HighResBloom.dll",
            "mystery.dll",
        ]);
        let (load, lines) = plan(&all, &Choice::default());
        // only plugins nothing in the engine carries: one the host must run, a patch the engine
        // lacks, and a file nobody has heard of
        assert_eq!(
            load,
            files(&["AnhNVSE.dll", "HighResBloom.dll", "mystery.dll"])
        );
        assert_eq!(lines.len(), 7, "{lines:?}");
        assert!(lines[0].contains("JIP_NVSE.dll: not loaded, the engine has it built in"));
        assert!(lines[1].contains("kNVSE.dll: not loaded, the engine has it built in"));
        assert!(lines[5].contains("VATSLagFix.dll: not loaded, the engine already has the fix"));
        assert!(lines[6].contains("CrashLogger.dll: not loaded, the engine does not need it"));
    }

    /// While kNVSE answers "not installed" its DLL is planned as any plugin; once its row
    /// switched it on, the DLL is carried (nv-rs#1336).
    #[test]
    fn knvse_dll_is_carried_only_while_the_built_in_answers() {
        let all = files(&["kNVSE.dll", "JIP_NVSE.dll"]);
        let mut e = Engine::new();
        assert!(!knvse::answers_installed(&mut e));
        let (load, lines) = plan(&all, &choice_for(&mut e));
        assert_eq!(load, files(&["kNVSE.dll"]));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("JIP_NVSE.dll: not loaded"));
        e.ext::<knvse::State>().answering = true;
        let (load, lines) = plan(&all, &choice_for(&mut e));
        assert!(load.is_empty(), "{load:?}");
        assert!(lines[0].contains("kNVSE.dll: not loaded, the engine has it built in"));
    }

    /// One start line says which kNVSE the player gets, in each case.
    #[test]
    fn the_start_line_names_the_knvse_the_player_gets() {
        assert_eq!(
            knvse_line(true, true, true),
            "kNVSE: built in (row NV_KNVSE_INSTALLED); kNVSE.dll is not loaded"
        );
        assert_eq!(
            knvse_line(true, false, false),
            "kNVSE: built in (row NV_KNVSE_INSTALLED)"
        );
        assert!(knvse_line(false, true, true).contains("goes to the plugin loader"));
        assert!(knvse_line(false, true, false).starts_with("kNVSE: none: the built-in is off"));
        assert!(knvse_line(false, true, false).contains("its commands are missing"));
        assert!(knvse_line(false, false, true).ends_with("there is no kNVSE.dll"));
    }

    #[test]
    fn the_players_pick_loads_a_carried_dll_and_skip_keeps_any_out() {
        let all = files(&["johnnyguitar.dll", "AnhNVSE.dll", "ShowOffNVSE.dll"]);
        let choice = Choice::parse(
            Some(" JohnnyGuitar.DLL ,showoffnvse.dll"),
            Some("ShowOffNVSE.dll,anhnvse.dll"),
        );
        let (load, lines) = plan(&all, &choice);
        assert_eq!(load, files(&["johnnyguitar.dll"]));
        assert!(
            lines[0].contains("johnnyguitar.dll: picked by the player (NV_PLUGIN_PICK)"),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("AnhNVSE.dll: not loaded, the player turned it off (NV_PLUGIN_SKIP)"),
            "{lines:?}"
        );
        // skip wins over pick
        assert!(
            lines[2].contains("ShowOffNVSE.dll: not loaded, the player turned it off"),
            "{lines:?}"
        );
    }

    #[test]
    fn on_with_an_empty_folder_says_so_and_loads_nothing() {
        let mut e = Engine::new();
        let lines = load_all(&mut e, Some("1"));
        assert!(plugin_host::enabled(&mut e));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("kNVSE: none"), "{lines:?}");
        assert!(lines[1].contains("0 in Data"), "{lines:?}");
        assert!(plugin_host::plugins_loaded(&mut e).is_empty());
    }

    #[test]
    fn a_runtime_folder_is_mapped_before_the_plugins() {
        let dir = std::env::temp_dir().join(format!("nv-plugin-rt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), b"not a dll").unwrap();
        std::fs::write(dir.join("broken.dll"), b"not a dll").unwrap();
        let mut e = Engine::new();
        let lines = load_with(&mut e, Some("1"), Some(dir.to_str().unwrap()));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("runtime broken.dll: not mapped")),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|l| l.contains("notes.txt")), "{lines:?}");
        let gone = load_runtime(&mut e, dir.join("nowhere").to_str().unwrap());
        assert!(gone[0].contains("cannot be read"), "{gone:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_verdicts_are_written_with_the_loader_off() {
        let path =
            std::env::temp_dir().join(format!("nv-plugin-verdicts-{}.json", std::process::id()));
        let mut e = Engine::new();
        let line = write_verdicts(&mut e, path.to_str().unwrap());
        assert!(line.contains("0 verdict(s) written"), "{line}");
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"plugins\""));
        std::fs::remove_file(&path).unwrap();
        let bad = write_verdicts(&mut e, "/nonexistent-folder/x.json");
        assert!(bad.contains("not written"), "{bad}");
    }

    #[test]
    fn off_without_the_variable() {
        let mut e = Engine::new();
        // Only the line on kNVSE, which every start has.
        let only_knvse = vec![knvse_line(false, false, false)];
        assert_eq!(load_all(&mut e, None), only_knvse);
        assert_eq!(load_all(&mut e, Some("0")), only_knvse);
        assert!(!plugin_host::enabled(&mut e));
    }
}
