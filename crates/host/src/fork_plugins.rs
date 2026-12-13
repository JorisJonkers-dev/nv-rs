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

/// One extender the engine builds in behind a switch: its DLL is refused only while the built-in
/// is on in the run, and is a plugin like any other while it is off.
pub struct BuiltInDll {
    /// The DLL's file name(s) in `Data\NVSE\Plugins`, compared without case.
    pub files: &'static [&'static str],
    /// The extender, as the log names it.
    pub name: &'static str,
    /// What switches the built-in on, for the log line.
    pub switch: &'static str,
    /// Whether the built-in is on in this run (read after the extenders installed).
    pub on: fn(&mut Engine) -> bool,
    /// The support report's note for the DLL while the built-in is off.
    pub off_note: &'static str,
}

/// Whether a built-in named `name` is in xNVSE's list of plugins (it answers "installed").
fn listed(e: &Engine, name: &str) -> bool {
    nvse::plugins::listed(e, name.as_bytes()).is_some()
}

/// The one table of the loader's rule for a built-in extender's DLL (the owner, 2026-12-13;
/// nv-rs#788, nv-rs#1336): file name(s) -> the built-in's switch. Every file here is a "built
/// in" row of `plugin_host::verdicts::CURATED`, and every such row is here or in
/// [`ALWAYS_CARRIED`] (the test `the_built_in_table_and_the_verdict_table_name_the_same_files`).
///
/// File names: `johnnyguitar.dll` is what JohnnyGuitar NVSE's release ships (the owner's
/// profile), `johnnyguitarnvse.dll` the name the built-in registers under (`johnnyguitar::FILE`);
/// `ShowOffNVSE.dll`, `nvse_stewie_tweaks.dll`, `ttw_nvse.dll`, `ui_organizer.dll` and `kNVSE.dll`
/// are the profile's files and their crates' names; `MCM.dll` is `mcm::FILE`; `AnhNVSE.dll` is
/// `anh_nvse::FILE`.
pub const BUILT_IN_DLLS: &[BuiltInDll] = &[
    // The host installs AnhNVSE in every run (it has no row), so its DLL is refused in every
    // start the host makes; the row asks xNVSE's list like the others, so a row for it later
    // needs no change here (nv-rs#1375).
    BuiltInDll {
        files: &[anh_nvse::FILE],
        name: "AnhNVSE",
        switch: "installed in every run",
        on: |e| listed(e, anh_nvse::NAME),
        off_note: "the built-in AnhNVSE is not installed in this run",
    },
    BuiltInDll {
        files: &["johnnyguitar.dll", johnnyguitar::FILE],
        name: "JohnnyGuitar NVSE",
        switch: "row NV_JG_EDITOR_IDS or NV_JG_INSTALLED, or Tale of Two Wastelands' plugins (NV_TTW_PLUGINS)",
        // Any part of the built-in (the owner, 2026-12-13): its editor ids alone already
        // patch what the DLL patches, so the DLL is refused then too, not only when the
        // built-in answers "installed".
        on: |e| johnnyguitar::on(e) || listed(e, johnnyguitar::NAME),
        off_note: "the built-in JohnnyGuitar NVSE is off (rows NV_JG_EDITOR_IDS and NV_JG_INSTALLED)",
    },
    BuiltInDll {
        files: &[KNVSE_DLL],
        name: "kNVSE",
        switch: "row NV_KNVSE_INSTALLED",
        on: knvse::answers_installed,
        off_note: "the built-in kNVSE is off (row NV_KNVSE_INSTALLED)",
    },
    BuiltInDll {
        files: &[mcm::FILE],
        name: "The Mod Configuration Menu",
        switch: "row NV_MCM",
        on: |e| listed(e, mcm::NAME),
        off_note: "the built-in Mod Configuration Menu plugin is off (row NV_MCM)",
    },
    BuiltInDll {
        files: &[stewie::FILE],
        name: "lStewieAl's Tweaks",
        switch: "row NV_STEWIE",
        on: |e| stewie::on(e),
        off_note: "the built-in lStewieAl's Tweaks rows are off (row NV_STEWIE)",
    },
    BuiltInDll {
        files: &[showoff::identity::DLL],
        name: "ShowOff xNVSE",
        switch: "Tale of Two Wastelands' plugins (NV_TTW_PLUGINS)",
        on: |e| listed(e, showoff::identity::NAME),
        off_note: "the built-in ShowOff xNVSE is off (NV_TTW_PLUGINS)",
    },
    BuiltInDll {
        files: &[ttw_nvse::FILE],
        name: "TTW NVSE",
        switch: "Tale of Two Wastelands' plugins (NV_TTW_PLUGINS)",
        on: |e| listed(e, ttw_nvse::NAME),
        off_note: "the built-in TTW NVSE is off (NV_TTW_PLUGINS)",
    },
    BuiltInDll {
        files: &[uio::FILE],
        name: "UI Organizer",
        switch: "row NV_UIO",
        on: |e| uio::on(e),
        off_note: "the built-in UI Organizer is off (row NV_UIO)",
    },
];

/// The "built in" rows of the verdict table whose DLL is refused in every run, each with why it
/// has no switch here: JIP LN is the extender the other built-ins are written against, and the
/// two patch plugins stand for single rows of the engine's own.
pub const ALWAYS_CARRIED: &[(&str, &str)] = &[
    ("jip_nvse.dll", "JIP LN NVSE is built in whole"),
    (
        "engineoptimizations.dll",
        "a patch plugin: its effect is rows of the engine",
    ),
    (
        "nvtf.dll",
        "a patch plugin: its effect is rows of the engine",
    ),
];

/// The row of [`BUILT_IN_DLLS`] that names `file` (without case, spaces around it dropped).
pub fn built_in_dll(file: &str) -> Option<&'static BuiltInDll> {
    let file = file.trim();
    BUILT_IN_DLLS
        .iter()
        .find(|b| b.files.iter().any(|f| f.eq_ignore_ascii_case(file)))
}

/// The player's choice ([`choice_from_env`]) with the run's built-ins that are off: while a
/// built-in of [`BUILT_IN_DLLS`] is off, its DLL is a plugin with no built-in counterpart
/// (nv-rs#1336). Read after the extenders installed.
pub fn choice_for(e: &mut Engine) -> plugin_host::verdicts::Choice {
    let mut choice = choice_from_env();
    for built_in in BUILT_IN_DLLS {
        if !(built_in.on)(e) {
            for file in built_in.files {
                choice = choice.with_built_in_off(file);
            }
        }
    }
    choice
}

/// The choice the loader's pass of this run was made with ([`load_files`]).
#[derive(Default)]
struct LoadChoice(Option<plugin_host::verdicts::Choice>);

/// The choice the verdicts are judged with: the one the load used, when the loader ran, so a
/// verdict follows each built-in's switch exactly as the load did (#1387). The switches cannot
/// be read again after the load: a built-in is "on" while its name is in the plugin list, and a
/// DLL loaded in its place (`ttw_nvse.dll`, `ShowOffNVSE.dll`, `johnnyguitar.dll` with their
/// built-ins off) registers that very name, so the switch then looks on and the loaded DLL's
/// verdict read "built into the engine". Without a load, the switches as they are.
pub fn verdict_choice(e: &mut Engine) -> plugin_host::verdicts::Choice {
    match e.ext::<LoadChoice>().0.clone() {
        Some(choice) => choice,
        None => choice_for(e),
    }
}

/// Tells the mod-support report, in every run, which built-ins of [`BUILT_IN_DLLS`] are off: the
/// engine has no answer for their DLLs then, whatever the report's own table says.
fn tell_support(e: &mut Engine) {
    for built_in in BUILT_IN_DLLS {
        if !(built_in.on)(e) {
            for file in built_in.files {
                fork_log::support::set_answer(
                    file,
                    fork_log::support::Answer::None,
                    built_in.off_note,
                );
            }
        }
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
                match (c, built_in_dll(file)) {
                    // A switched built-in is carried only while it is on.
                    (Class::BuiltIn, Some(b)) => format!(
                        "the engine has it built in: {} is on ({}); with the built-in off the DLL loads as any other plugin",
                        b.name, b.switch
                    ),
                    (Class::BuiltIn, None) => "the engine has it built in".to_string(),
                    (Class::EngineHasFix, _) => "the engine already has the fix".to_string(),
                    _ => "the engine does not need it".to_string(),
                }
            )),
            Decision::Skipped => lines.push(format!(
                "plugin DLLs: {file}: not loaded, the player turned it off ({SKIP_ENV})"
            )),
        }
    }
    (load, lines)
}

/// The DLLs of `files` the loader leaves out, each with why in a few words: what a plugin that
/// looks for one of them is told about (Depth Resolve, Vanilla Plus AO and Vanilla Plus Terrain
/// look for `Fallout Shader Loader.dll` and give up without it).
pub fn left_out(files: &[String], choice: &plugin_host::verdicts::Choice) -> Vec<(String, String)> {
    use plugin_host::verdicts::{decide, Class, Decision};
    files
        .iter()
        .filter_map(|file| {
            let why = match decide(file, choice) {
                Decision::Load | Decision::Picked(_) => return None,
                Decision::Carried(Class::BuiltIn) => "the engine has it built in",
                Decision::Carried(Class::EngineHasFix) => "the engine already has the fix",
                Decision::Carried(_) => "the engine does not need it",
                Decision::Skipped => "the player turned it off",
            };
            Some((file.clone(), why.to_string()))
        })
        .collect()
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
    let choice = verdict_choice(e);
    let v = plugin_host::verdicts::verdicts_with(e, &names, &choice);
    match std::fs::write(path, plugin_host::verdicts::to_json(&v)) {
        Ok(()) => format!("plugin DLLs: {} verdict(s) written to {path}", v.len()),
        Err(err) => format!("plugin DLLs: verdicts not written to {path}: {err}"),
    }
}

/// A plugin that had loaded was marked failed (nv-rs#1393): one warning in the play log, where
/// before only the error stream had the plugin host's line, and the verdict file written again
/// so its record says "failed after load" and where. Returns the lines for the log.
pub fn failed_after_load_lines(
    e: &mut Engine,
    file: &str,
    why: &str,
    verdicts: Option<&str>,
) -> Vec<String> {
    let mut lines = vec![format!(
        "plugin DLLs: {file} failed after its load and is off from here on (its commands are \
         out of the table, the game's table words it replaced are the game's again): {why}"
    )];
    if let Some(path) = verdicts.filter(|p| !p.is_empty()) {
        lines.push(write_verdicts(e, path));
    }
    lines
}

/// [`failed_after_load_lines`] as the plugin host calls it, the lines to the play log.
fn failed_after_load(e: &mut Engine, file: &str, why: &str) {
    let path = std::env::var(VERDICTS_ENV).ok();
    for (i, line) in failed_after_load_lines(e, file, why, path.as_deref())
        .into_iter()
        .enumerate()
    {
        if i == 0 {
            fork_log::warn!(target: "host", "{line}");
        } else {
            fork_log::info!(target: "host", "{line}");
        }
    }
}

/// Switches the loader on when the variable says so and loads the folder's DLLs. Returns the lines
/// for the log: first the one on the kNVSE the player gets ([`knvse_line`]), in every run.
pub fn load_all(e: &mut Engine, var: Option<&str>) -> Vec<String> {
    tell_support(e);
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
            Ok(bytes) => {
                let mapped = plugin_host::supply_runtime(e, &name, &bytes);
                lines.push(runtime_line(&name, &mapped));
            }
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
    plugin_host::set_failed_hook(e, Some(failed_after_load));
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
    lines.extend(load_files(e, &files, |e, file| {
        let mut path = FOLDER.to_vec();
        path.push(b'\\');
        path.extend_from_slice(file.as_bytes());
        engine_core::mod_files::read(e, &path)
    }));
    lines
}

/// The loader's path for the folder's DLLs `files`, their bytes from `read`: each one the run's
/// choice leaves out gets its line and is never read; the others are mapped, queried and loaded.
pub fn load_files(
    e: &mut Engine,
    files: &[String],
    read: impl Fn(&Engine, &str) -> Option<Vec<u8>>,
) -> Vec<String> {
    let choice = choice_for(e);
    e.ext::<LoadChoice>().0 = Some(choice.clone());
    let (wanted, mut lines) = plan(files, &choice);
    plugin_host::set_left_out(e, &left_out(files, &choice));
    let mut todo: Vec<(String, Vec<u8>)> = Vec::new();
    for file in wanted {
        match read(e, &file) {
            Some(bytes) => todo.push((file, bytes)),
            None => lines.push(format!("plugin DLLs: {file}: cannot be read")),
        }
    }
    // As xNVSE does: every DLL mapped, then each queried, then each loaded.
    let results = plugin_host::load_many(e, &todo);
    let mut refused = Vec::new();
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
            Err(err) => lines.push(not_loaded_line(file, &err, &mut refused)),
        }
    }
    lines.extend(report_lines(plugin_host::reports(e), &refused));
    lines
}

/// The line for a runtime DLL the player supplied.
fn runtime_line(name: &str, mapped: &Result<(), plugin_host::LoadError>) -> String {
    match mapped {
        Ok(()) => format!("plugin DLLs: runtime {name}: mapped"),
        Err(err) => format!("plugin DLLs: runtime {name}: not mapped: {err}"),
    }
}

/// The one line for a DLL that was not loaded, the reason in plain words (#1388: it read
/// `Refused("...")` with escaped quotes). The refusal is noted in `refused`, so the plugin
/// host's own report of it is not written again ([`report_lines`]).
fn not_loaded_line(
    file: &str,
    err: &plugin_host::LoadError,
    refused: &mut Vec<(String, String)>,
) -> String {
    let why = err.to_string();
    let line = format!("plugin DLLs: {file}: not loaded: {why}");
    refused.push((file.to_string(), why));
    line
}

/// The plugin host's report lines for the log, without those that only repeat a refusal
/// already written ([`not_loaded_line`]): the host reports a refusal as `file: reason` or
/// `file: not loaded: reason`.
fn report_lines(reports: Vec<String>, refused: &[(String, String)]) -> Vec<String> {
    reports
        .into_iter()
        .filter(|l| {
            !refused.iter().any(|(file, why)| {
                l.strip_prefix(file.as_str())
                    .and_then(|rest| rest.strip_prefix(": "))
                    .is_some_and(|rest| {
                        rest == why || rest.strip_prefix("not loaded: ") == Some(why)
                    })
            })
        })
        .map(|l| format!("plugin DLLs: {l}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use plugin_host::verdicts::Choice;

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    /// #1388: a refused DLL has one log line, in plain words: the refusal as the error's
    /// `Display`, and the plugin host's own report of the same refusal is not repeated after it.
    #[test]
    fn a_refused_dll_gets_one_line_in_plain_words() {
        use plugin_host::LoadError;
        let ended = "NVSEPlugin_Load: asked the process to end";
        let twice = "a plugin named \"AnhNVSE\" is registered already (AnhNVSE.dll): \
                     NVSEPlugin_Load not called";
        let mut refused = Vec::new();
        let mut lines = vec![
            not_loaded_line(
                "DepthResolve.dll",
                &LoadError::Refused(ended.into()),
                &mut refused,
            ),
            not_loaded_line(
                "AnhNVSE.dll",
                &LoadError::Refused(twice.into()),
                &mut refused,
            ),
            not_loaded_line("Many.dll", &LoadError::TooMany, &mut refused),
        ];
        let reports = vec![
            format!("DepthResolve.dll: {ended}"),
            format!("AnhNVSE.dll: not loaded: {twice}"),
            "DepthResolve.dll: patches the game's code: 2 write(s), 8 byte(s), dropped".to_string(),
            "Other.dll: NVSEPlugin_Load: asked the process to end".to_string(),
        ];
        lines.extend(report_lines(reports, &refused));
        assert_eq!(
            lines,
            [
                "plugin DLLs: DepthResolve.dll: not loaded: NVSEPlugin_Load: asked the process to end",
                "plugin DLLs: AnhNVSE.dll: not loaded: a plugin named \"AnhNVSE\" is registered \
                 already (AnhNVSE.dll): NVSEPlugin_Load not called",
                "plugin DLLs: Many.dll: not loaded: more plugins than the host has room for",
                "plugin DLLs: DepthResolve.dll: patches the game's code: 2 write(s), 8 byte(s), dropped",
                "plugin DLLs: Other.dll: NVSEPlugin_Load: asked the process to end",
            ]
        );
        assert!(
            lines
                .iter()
                .all(|l| !l.contains("Refused(") && !l.contains('\\')),
            "no debug form: {lines:?}"
        );
        assert_eq!(
            runtime_line("msvcp140.dll", &Err(LoadError::Pe("not a PE file".into()))),
            "plugin DLLs: runtime msvcp140.dll: not mapped: not a PE file"
        );
        assert_eq!(
            runtime_line("msvcp140.dll", &Ok(())),
            "plugin DLLs: runtime msvcp140.dll: mapped"
        );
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
            "supNVSE.dll",
            "HighResBloom.dll",
            "mystery.dll",
        ]);
        let (load, lines) = plan(&all, &Choice::default());
        // only plugins nothing in the engine carries: one the host must run, a patch the engine
        // lacks, and a file nobody has heard of
        assert_eq!(
            load,
            files(&["supNVSE.dll", "HighResBloom.dll", "mystery.dll"])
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

    /// A listed record in xNVSE's list, as a built-in's install leaves it when it is on.
    fn list(e: &mut Engine, file: &'static str, name: &'static str, base: u32, listed: bool) {
        nvse::plugins::register(
            e,
            nvse::plugins::BuiltIn {
                file,
                name,
                version: 1,
                opcode_base: base,
                listed,
                listener: None,
                save: None,
                load: None,
                pre_load: None,
                new_game: None,
            },
        );
    }

    /// Switches the built-in of the row named `name` on, as its install does.
    fn switch_on(e: &mut Engine, name: &str) {
        match name {
            "JohnnyGuitar NVSE" => list(e, johnnyguitar::FILE, johnnyguitar::NAME, 0x3100, true),
            "kNVSE" => e.ext::<knvse::State>().answering = true,
            "The Mod Configuration Menu" => list(e, mcm::FILE, mcm::NAME, mcm::OPCODE_BASE, true),
            "lStewieAl's Tweaks" => e.ext::<stewie::Stewie>().installed = true,
            "ShowOff xNVSE" => list(
                e,
                showoff::identity::DLL,
                showoff::identity::NAME,
                0x3d00,
                true,
            ),
            "TTW NVSE" => list(e, ttw_nvse::FILE, ttw_nvse::NAME, 0x3800, true),
            "UI Organizer" => e.set_uio(true),
            "AnhNVSE" => list(
                e,
                anh_nvse::FILE,
                anh_nvse::NAME,
                anh_nvse::OPCODE_BASE,
                true,
            ),
            other => panic!("{other}: a row of BUILT_IN_DLLS this test cannot switch on"),
        }
    }

    fn every_switched_file() -> Vec<String> {
        BUILT_IN_DLLS
            .iter()
            .flat_map(|b| b.files.iter().map(|f| f.to_string()))
            .collect()
    }

    /// The owner's rule of 2026-12-13: the DLL of an extender the engine builds in behind a
    /// switch is refused only while that built-in is on, with one line saying why; with the
    /// built-in off it is planned as any other plugin. Row by row, each alone.
    #[test]
    fn a_switched_built_ins_dll_is_refused_only_while_the_built_in_is_on() {
        let all = every_switched_file();
        assert!(
            [
                "johnnyguitar.dll",
                "ShowOffNVSE.dll",
                "ttw_nvse.dll",
                "nvse_stewie_tweaks.dll",
                "MCM.dll",
                "ui_organizer.dll",
                "kNVSE.dll",
                "AnhNVSE.dll"
            ]
            .iter()
            .all(|f| all.iter().any(|a| a.eq_ignore_ascii_case(f))),
            "{all:?}"
        );
        let mut e = Engine::new();
        let (load, lines) = plan(&all, &choice_for(&mut e));
        assert_eq!(load, all, "every built-in is off: each DLL is a plugin");
        assert!(lines.is_empty(), "{lines:?}");
        for row in BUILT_IN_DLLS {
            let mut e = Engine::new();
            switch_on(&mut e, row.name);
            assert!((row.on)(&mut e), "{}", row.name);
            let (load, lines) = plan(&all, &choice_for(&mut e));
            let others: Vec<String> = all
                .iter()
                .filter(|f| !row.files.contains(&f.as_str()))
                .cloned()
                .collect();
            assert_eq!(load, others, "{}: only its own DLL is refused", row.name);
            assert_eq!(
                lines.len(),
                row.files.len(),
                "one line per refused DLL: {lines:?}"
            );
            for (file, line) in row.files.iter().zip(&lines) {
                assert_eq!(
                    *line,
                    format!(
                        "plugin DLLs: {file}: not loaded, the engine has it built in: {} is on ({}); with the built-in off the DLL loads as any other plugin",
                        row.name, row.switch
                    )
                );
            }
            // Without case, as the folder may spell it.
            let upper = row.files[0].to_ascii_uppercase();
            assert!(plan(&[upper], &choice_for(&mut e)).0.is_empty());
        }
    }

    /// The owner's decision of 2026-12-13: JohnnyGuitar's DLL is refused while ANY part of the
    /// built-in is on, so also with only its editor ids on (row NV_JG_EDITOR_IDS, the fixes
    /// preset), when it does not answer "installed": the editor ids' record is in xNVSE's list,
    /// not listed.
    #[test]
    fn johnnyguitars_dll_is_refused_with_only_its_editor_ids_on() {
        let all = files(&["johnnyguitar.dll", "JohnnyGuitarNVSE.dll", "mystery.dll"]);
        let mut e = Engine::new();
        let (load, _) = plan(&all, &choice_for(&mut e));
        assert_eq!(load, all, "every part off: the DLL is a plugin");
        // As `johnnyguitar::install` leaves it with the editor ids' row on.
        e.ext::<johnnyguitar::JohnnyGuitar>().installed = true;
        list(
            &mut e,
            johnnyguitar::FILE,
            johnnyguitar::NAME,
            0x3100,
            false,
        );
        assert!(
            !listed(&e, johnnyguitar::NAME),
            "it does not answer installed"
        );
        let row = built_in_dll("johnnyguitar.dll").unwrap();
        assert!((row.on)(&mut e));
        let (load, lines) = plan(&all, &choice_for(&mut e));
        assert_eq!(load, files(&["mystery.dll"]));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            lines[0],
            "plugin DLLs: johnnyguitar.dll: not loaded, the engine has it built in: JohnnyGuitar NVSE is on (row NV_JG_EDITOR_IDS or NV_JG_INSTALLED, or Tale of Two Wastelands' plugins (NV_TTW_PLUGINS)); with the built-in off the DLL loads as any other plugin"
        );
        // jip_nvse.dll has no switch: refused in every run, as before.
        let mut e = Engine::new();
        assert!(plan(&files(&["jip_nvse.dll"]), &choice_for(&mut e))
            .0
            .is_empty());
    }

    /// nv-rs#788: the loader's table of switched built-ins and the verdict table's "built in"
    /// rows name the same files, so neither can gain or lose one unnoticed: every "built in" row
    /// is switched ([`BUILT_IN_DLLS`]) or always carried ([`ALWAYS_CARRIED`]), never both, and
    /// each name is there once.
    #[test]
    fn the_built_in_table_and_the_verdict_table_name_the_same_files() {
        use plugin_host::verdicts::{Class, CURATED};
        let mut verdict_rows: Vec<String> = CURATED
            .iter()
            .filter(|r| r.1 == Class::BuiltIn)
            .map(|r| r.0.to_string())
            .collect();
        verdict_rows.sort();
        let mut ours: Vec<String> = every_switched_file()
            .iter()
            .map(|f| f.to_ascii_lowercase())
            .chain(ALWAYS_CARRIED.iter().map(|c| c.0.to_string()))
            .collect();
        ours.sort();
        let count = ours.len();
        ours.dedup();
        assert_eq!(ours.len(), count, "a file is named twice: {ours:?}");
        assert_eq!(ours, verdict_rows);
        // The verdict follows the switch for each: built in while on, judged as a plugin while off.
        for row in BUILT_IN_DLLS {
            let mut e = Engine::new();
            let off = choice_for(&mut e);
            switch_on(&mut e, row.name);
            let on = choice_for(&mut e);
            for file in row.files {
                use plugin_host::verdicts::verdict_with;
                assert_eq!(
                    verdict_with(file, None, &on).verdict,
                    "built into the engine"
                );
                let v = verdict_with(file, None, &off);
                assert_ne!(v.verdict, "built into the engine", "{file}");
                assert!(v
                    .reason
                    .starts_with("the engine's built-in is off in this run"));
            }
        }
        // An always-carried built-in has no switch: refused in every run.
        let mut e = Engine::new();
        let files: Vec<String> = ALWAYS_CARRIED.iter().map(|c| c.0.to_string()).collect();
        let (load, lines) = plan(&files, &choice_for(&mut e));
        assert!(load.is_empty(), "{load:?}");
        assert!(lines
            .iter()
            .all(|l| l.ends_with("not loaded, the engine has it built in")));
    }

    /// The load path itself, with a built-in's file and one nothing carries (nv-rs#788): the
    /// refused DLL is never read; with the built-in off both go to the host.
    #[test]
    fn the_load_path_reads_a_built_ins_dll_only_while_the_built_in_is_off() {
        let all = files(&["mystery.dll", "ShowOffNVSE.dll"]);
        let read = std::cell::RefCell::new(Vec::new());
        let reader = |_: &Engine, file: &str| {
            read.borrow_mut().push(file.to_string());
            Some(b"not a dll".to_vec())
        };
        let mut e = Engine::new();
        plugin_host::set_enabled(&mut e, true);
        let lines = load_files(&mut e, &all, reader);
        assert_eq!(*read.borrow(), all, "the built-in is off: both are read");
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("plugin DLLs: ShowOffNVSE.dll: not loaded: ")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("plugin DLLs: mystery.dll: not loaded: ")),
            "{lines:?}"
        );

        read.borrow_mut().clear();
        let mut e = Engine::new();
        plugin_host::set_enabled(&mut e, true);
        switch_on(&mut e, "ShowOff xNVSE");
        let lines = load_files(&mut e, &all, reader);
        assert_eq!(
            *read.borrow(),
            files(&["mystery.dll"]),
            "the refused DLL is not read"
        );
        assert!(
            lines.iter().any(|l| l.starts_with(
                "plugin DLLs: ShowOffNVSE.dll: not loaded, the engine has it built in: ShowOff xNVSE is on"
            )),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("plugin DLLs: mystery.dll: not loaded: ")),
            "{lines:?}"
        );
    }

    /// The mod-support report follows the switch too: with a built-in off, its DLL has no answer
    /// in this run, whatever the report's own table says (nv-rs#788).
    #[test]
    fn the_support_report_has_no_answer_for_a_built_in_that_is_off() {
        let mut e = Engine::new();
        load_all(&mut e, None);
        for row in BUILT_IN_DLLS {
            for file in row.files {
                assert_eq!(
                    fork_log::support::answer_for(file),
                    (fork_log::support::Answer::None, row.off_note),
                    "{file}"
                );
            }
        }
    }

    /// nv-rs#1375: in a start as the host makes it (AnhNVSE installed in every run), AnhNVSE.dll
    /// is refused as built in and never read.
    #[test]
    fn anhnvse_dll_is_refused_while_the_built_in_is_installed() {
        let mut e = Engine::new();
        plugin_host::set_enabled(&mut e, true);
        switch_on(&mut e, "AnhNVSE");
        let lines = load_files(&mut e, &files(&["AnhNVSE.dll"]), |_, file| {
            panic!("{file} is read")
        });
        assert_eq!(
            lines,
            vec!["plugin DLLs: AnhNVSE.dll: not loaded, the engine has it built in: AnhNVSE is on (installed in every run); with the built-in off the DLL loads as any other plugin".to_string()]
        );
    }

    /// What the loader tells the plugin host it left out, for the line a dependant gets.
    #[test]
    fn the_left_out_dlls_carry_their_reason() {
        let all = files(&[
            "DepthResolve.dll",
            "Fallout Shader Loader.dll",
            "jip_nvse.dll",
            "CrashLogger.dll",
            "yUI.dll",
        ]);
        let choice = Choice::parse(None, Some("yui.dll"));
        let pairs = |v: Vec<(String, String)>| -> Vec<String> {
            v.into_iter().map(|(f, w)| format!("{f}: {w}")).collect()
        };
        assert_eq!(
            pairs(left_out(&all, &choice)),
            vec![
                "Fallout Shader Loader.dll: the engine already has the fix",
                "jip_nvse.dll: the engine has it built in",
                "CrashLogger.dll: the engine does not need it",
                "yUI.dll: the player turned it off",
            ]
        );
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
        let all = files(&["johnnyguitar.dll", "supNVSE.dll", "ShowOffNVSE.dll"]);
        let choice = Choice::parse(
            Some(" JohnnyGuitar.DLL ,showoffnvse.dll"),
            Some("ShowOffNVSE.dll,supnvse.dll"),
        );
        let (load, lines) = plan(&all, &choice);
        assert_eq!(load, files(&["johnnyguitar.dll"]));
        assert!(
            lines[0].contains("johnnyguitar.dll: picked by the player (NV_PLUGIN_PICK)"),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("supNVSE.dll: not loaded, the player turned it off (NV_PLUGIN_SKIP)"),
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

    /// #1387: the verdict follows the built-in's switch as the load did. With the built-in TTW
    /// NVSE off, `ttw_nvse.dll` is loaded as a plugin and registers under its own name, which is
    /// the built-in's name too: read again after the load, the switch looked on and the verdict
    /// said "built into the engine" beside `loaded: true` and the DLL's nine commands.
    #[test]
    fn the_verdict_of_a_loaded_built_ins_dll_follows_the_switch_the_load_used() {
        use plugin_host::verdicts::{verdict_with, Observed};
        let mut e = Engine::new();
        plugin_host::set_enabled(&mut e, true);
        let all = files(&[ttw_nvse::FILE]);
        // The loader's pass: the built-in is off, so the DLL is planned (its bytes are no DLL
        // here; what the host saw of the real one is given below).
        let lines = load_files(&mut e, &all, |_, _| Some(b"MZ".to_vec()));
        assert!(
            lines.iter().all(|l| !l.contains("built in")),
            "planned as a plugin: {lines:?}"
        );
        // The loaded DLL registers its name in the plugin list, as the built-in would.
        list(&mut e, ttw_nvse::FILE, ttw_nvse::NAME, 0x3800, true);
        assert!((built_in_dll(ttw_nvse::FILE).unwrap().on)(&mut e));
        let seen = Observed {
            mapped: true,
            queried: true,
            loaded: true,
            commands: 9,
            patch_writes: 20,
            patch_bytes: 62,
            stopped: None,
            failed_after_load: false,
            missing_imports: 32,
        };
        let v = verdict_with(ttw_nvse::FILE, Some(seen), &verdict_choice(&mut e));
        assert_eq!(v.verdict, "serves commands", "{}", v.reason);
        assert!(
            v.reason.contains("built-in is off in this run")
                && v.reason.contains("9 command(s), 20 write(s)"),
            "{}",
            v.reason
        );
        // A run that loaded nothing reads the switches as they are.
        let mut e = Engine::new();
        list(&mut e, ttw_nvse::FILE, ttw_nvse::NAME, 0x3800, true);
        let v = verdict_with(ttw_nvse::FILE, None, &verdict_choice(&mut e));
        assert_eq!(v.verdict, "built into the engine");
    }

    /// nv-rs#1393: a plugin marked failed after its load gets a line for the play log, and the
    /// verdict file is written again when the run writes one.
    #[test]
    fn a_failure_after_load_gets_a_log_line_and_the_verdict_file_again() {
        let path = std::env::temp_dir().join(format!(
            "nv-plugin-verdicts-after-{}.json",
            std::process::id()
        ));
        let mut e = Engine::new();
        let why = "the game's call into 0x20102700: wanted the game's function 0x00b97fa0";
        let lines =
            failed_after_load_lines(&mut e, "Alpha Fixes.dll", why, Some(path.to_str().unwrap()));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].starts_with("plugin DLLs: Alpha Fixes.dll failed after its load")
                && lines[0].ends_with(why),
            "{lines:?}"
        );
        assert!(lines[1].contains("verdict(s) written"), "{lines:?}");
        assert!(path.exists());
        std::fs::remove_file(&path).unwrap();
        // No verdict file asked for: the line alone.
        assert_eq!(failed_after_load_lines(&mut e, "a.dll", why, None).len(), 1);
        assert_eq!(
            failed_after_load_lines(&mut e, "a.dll", why, Some("")).len(),
            1
        );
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
