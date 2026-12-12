//! The keys of the plugin INI files mods ship (#508): for each file a built-in extender reads,
//! every key the original plugin reads, and what the engine does with it
//! (`data/plugin_ini_keys.tsv`): honoured (it behaves as the original, the reader named), moot
//! (nothing in the engine for it to change, the reason named) or ignored (read but not acted on,
//! the reason named). The table is a data file so the Toolbox can show it.
//!
//! When an extender reads its file, [`report`] writes one line to the port's log for each key in
//! it the engine does not honour: an ignored or moot key with its reason, a key the table does
//! not know as unknown; each file and key once a run. Keys are matched as Windows'
//! `GetPrivateProfileStringA` finds them (no case; a `;` line is a note; a heading is the text from
//! its `[` to the first `]`; a key is the text before the first `=`, trimmed). The files are read
//! only: nothing here writes one back.

use engine_core::prelude::*;
use std::collections::HashSet;

/// The table: file, section, key, treatment, and the reader or the reason.
pub const TABLE: &str = include_str!("../data/plugin_ini_keys.tsv");

/// What the engine does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treatment {
    Honoured,
    Moot,
    Ignored,
}

/// One row of [`TABLE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub file: &'static str,
    pub section: &'static str,
    pub key: &'static str,
    pub treatment: Treatment,
    /// The engine's reader (honoured) or why the key changes nothing (moot, ignored).
    pub note: &'static str,
}

/// The rows of [`TABLE`] (`#` and empty lines are not rows).
pub fn rows() -> Vec<Row> {
    TABLE
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| {
            let f: Vec<&'static str> = line.split('\t').collect();
            assert_eq!(f.len(), 5, "plugin_ini_keys.tsv: {line}");
            let treatment = match f[3] {
                "honoured" => Treatment::Honoured,
                "moot" => Treatment::Moot,
                "ignored" => Treatment::Ignored,
                other => panic!("plugin_ini_keys.tsv: treatment {other}: {line}"),
            };
            Row {
                file: f[0],
                section: f[1],
                key: f[2],
                treatment,
                note: f[4],
            }
        })
        .collect()
}

/// The row of a key, found without case.
pub fn find(file: &str, section: &str, key: &str) -> Option<Row> {
    rows().into_iter().find(|r| {
        r.file.eq_ignore_ascii_case(file)
            && r.section.eq_ignore_ascii_case(section)
            && r.key.eq_ignore_ascii_case(key)
    })
}

/// The (section, key) pairs of a file's text, in order, as `GetPrivateProfileStringA` sees them:
/// lines end at CR, LF or CR LF; blank lines and `;` lines are left out; a heading opens a section
/// (the text from `[` to the first `]` or the line's end, trimmed); a key before any heading has no
/// section and is not read.
pub fn keys(text: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut section: Option<String> = None;
    for line in text.split(|&c| c == b'\n' || c == b'\r') {
        let line = line.trim_ascii();
        if line.is_empty() || line[0] == b';' {
            continue;
        }
        if line[0] == b'[' {
            let body = &line[1..];
            let end = body.iter().position(|&c| c == b']').unwrap_or(body.len());
            section = Some(String::from_utf8_lossy(body[..end].trim_ascii()).into_owned());
            continue;
        }
        let Some(s) = &section else {
            continue;
        };
        let end = line.iter().position(|&c| c == b'=').unwrap_or(line.len());
        let key = String::from_utf8_lossy(line[..end].trim_ascii()).into_owned();
        if !key.is_empty() {
            out.push((s.clone(), key));
        }
    }
    out
}

/// The log lines for a file's text: each key the engine does not honour, once.
pub fn audit(file: &str, text: &[u8]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (section, key) in keys(text) {
        if !seen.insert((section.to_ascii_lowercase(), key.to_ascii_lowercase())) {
            continue;
        }
        let line = match find(file, &section, &key) {
            Some(r) if r.treatment == Treatment::Honoured => continue,
            Some(r) => format!(
                "{file}: [{section}] {key} is {} by the engine: {}",
                if r.treatment == Treatment::Moot {
                    "moot"
                } else {
                    "ignored"
                },
                r.note
            ),
            None => format!("{file}: [{section}] {key} is not a key the engine knows: ignored"),
        };
        out.push(line);
    }
    out
}

/// What this run logged already.
#[derive(Default)]
pub struct State {
    logged: HashSet<String>,
    /// The lines logged, in order (for the tests and the support report).
    pub lines: Vec<String>,
}

/// Where a line goes: the host's log (its text file and JSON lines, docs/fork/LOGGING.md), set by
/// the host at the start ([`set_sink`]); stderr while none is set (a unit test, a tool that
/// starts no host).
static SINK: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// The host's log for the lines (`plugin INI: ` and the line); the first call wins.
pub fn set_sink(sink: fn(&str)) {
    let _ = SINK.set(sink);
}

/// An extender read `file` (its name as the table has it): its keys the engine does not honour go
/// to the port's log, each once a run.
pub fn report(e: &mut Engine, file: &str, text: &[u8]) {
    for line in audit(file, text) {
        let st = e.ext::<State>();
        if st.logged.insert(line.to_ascii_lowercase()) {
            let text = format!("plugin INI: {line}");
            match SINK.get() {
                Some(sink) => sink(&text),
                None => eprintln!("{text}"),
            }
            st.lines.push(line);
        }
    }
}

/// For a file no reader of the engine reads (its plugin's settings are not built): the file read
/// through the game's own file calls (`path` relative to the game's folder, as the plugin opens
/// it), and its keys reported as [`report`] does. Nothing when the file is not there, or when the
/// engine has no file calls (a unit test's stand-in engine).
pub fn report_file(e: &mut Engine, file: &str, path: &[u8]) {
    if !can_read_files(e) {
        return;
    }
    if let Some(text) = crate::saveload::read_file(e, path) {
        report(e, file, &text);
    }
}

/// Whether the game's file calls are there to read a plugin's file with (a unit test's stand-in
/// engine has none).
pub fn can_read_files(e: &Engine) -> bool {
    crate::log::can_write(e) && e.is_registered(crate::saveload::READ_FILE)
}

/// `nvse_config.ini` (`Utilities.cpp`'s `s_configPath`), which xNVSE reads its options from.
pub const NVSE_CONFIG_PATH: &[u8] = b"Data\\NVSE\\nvse_config.ini";

#[cfg(test)]
#[path = "plugin_ini_tests.rs"]
mod tests;
