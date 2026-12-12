//! Tests of the plugin INI keys table and its log lines.

use super::*;

/// Every row is well formed and each file, section and key is there once (no case).
#[test]
fn the_table_has_each_key_once() {
    let rows = rows();
    assert!(rows.len() >= 50);
    let mut seen = HashSet::new();
    for r in &rows {
        assert!(!r.note.is_empty(), "{r:?}");
        let k = (
            r.file.to_ascii_lowercase(),
            r.section.to_ascii_lowercase(),
            r.key.to_ascii_lowercase(),
        );
        assert!(seen.insert(k), "twice: {r:?}");
    }
}

/// Keys as `GetPrivateProfileStringA` finds them: CR, LF or CR LF lines; `;` notes and blank
/// lines left out; a heading up to its `]`; a key before `=`, trimmed; none before a heading.
#[test]
fn keys_are_read_as_windows_reads_them() {
    let text = b"early=1\r\n[ GamePatches ] x\n ; note\n\n  bA = 1\rbB\n[Other\nc=d=e\n";
    assert_eq!(
        keys(text),
        [
            ("GamePatches".to_string(), "bA".to_string()),
            ("GamePatches".to_string(), "bB".to_string()),
            ("Other".to_string(), "c".to_string()),
        ]
    );
}

/// An honoured key says nothing; a moot one, an ignored one and an unknown one each one line,
/// matched without case; a key twice in the file once.
#[test]
fn only_the_keys_not_honoured_are_named() {
    let text =
        b"[gamepatches]\nBIGNOREDTDRFIX=1\nbEnableNVACAlerts=1\nbEnableNVACAlerts=0\nbWhat=1\n";
    let lines = audit("JIP_NVSE.INI", text);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("JIP_NVSE.INI: [gamepatches] bEnableNVACAlerts is moot"));
    assert!(lines[1].ends_with("bWhat is not a key the engine knows: ignored"));
    assert!(audit("jip_nvse.ini", b"[GamePatches]\nbIgnoreDTDRFix=0\n").is_empty());
}

/// The log has each line once a run, however often the file is read.
#[test]
fn each_line_is_logged_once_a_run() {
    let mut e = Engine::new();
    let text = b"[General]\nbBlendSmoothing=0\nbOdd=1\n";
    report(&mut e, "kNVSE.ini", text);
    report(&mut e, "kNVSE.ini", text);
    let lines = e.ext::<State>().lines.clone();
    assert_eq!(lines.len(), 2, "{lines:?}");
}
