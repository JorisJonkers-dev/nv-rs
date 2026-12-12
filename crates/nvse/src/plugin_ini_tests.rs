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

/// A synthetic `JohnnyGuitar.ini` and `nvse_config.ini` as their mods ship them: every key of
/// each is in the table (none named unknown), and none is honoured yet.
#[test]
fn johnnyguitar_and_nvse_config_keys_are_known() {
    let jg = b"[MAIN]\r\nbJIPFixes=1\r\nbBSAUpgrade=1\r\niFPSLimitLoadScreen=0\r\n\
[Archives]\r\nbFullOffsetRange=1\r\n[JIP]\r\nbWorldSpaceShellCasings=0\r\n\
[DeathResponses]\r\niDeathSoundMAXTimer=10\r\n";
    let lines = audit("JohnnyGuitar.ini", jg);
    assert_eq!(lines.len(), 6, "{lines:?}");
    assert!(
        lines
            .iter()
            .all(|l| l.contains(" is ignored by the engine: ")),
        "{lines:?}"
    );
    let config = b"[RELEASE]\nbWarnScriptErrors=1\nLogLevel=0\n[Memory]\nFileHeapSizeMB=0\n[Logging]\nbAppendErrorLogs=0\n";
    let lines = audit("nvse_config.ini", config);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[2].contains("FileHeapSizeMB is moot"), "{lines:?}");
    assert!(!lines
        .iter()
        .any(|l| l.contains("not a key the engine knows")));
}

/// With no file calls (a stand-in engine) a file no reader reads is passed over.
#[test]
fn without_file_calls_nothing_is_read() {
    let mut e = Engine::new();
    report_file(&mut e, "nvse_config.ini", NVSE_CONFIG_PATH);
    assert!(e.ext::<State>().lines.is_empty());
}

/// With the host's log set ([`set_sink`]) each line goes there, `plugin INI: ` before it, not only
/// to stderr (the host's text log and JSON lines had none of them).
#[test]
fn the_lines_reach_the_hosts_log() {
    use std::sync::Mutex;
    static GOT: Mutex<Vec<String>> = Mutex::new(Vec::new());
    fn sink(line: &str) {
        GOT.lock().unwrap().push(line.to_string());
    }
    set_sink(sink);
    let mut e = Engine::new();
    report(&mut e, "sink_test.ini", b"[Sink]\nbSinkKey=1\n");
    let got: Vec<String> = GOT
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("sink_test.ini"))
        .cloned()
        .collect();
    assert_eq!(
        got,
        ["plugin INI: sink_test.ini: [Sink] bSinkKey is not a key the engine knows: ignored"]
    );
}
