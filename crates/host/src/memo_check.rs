//! Fork-owned (docs/fork/MEMO-CHECK.md): turns the engine's memo check on and sends its errors to the
//! log, where a soak and a sweep count them.

use engine_core::memo_check;

/// Turns the check on as `NV_MEMO_CHECK` says, on by default in a debug build. A value it does not
/// know is an error in the log, and the build's default is used.
pub fn install() {
    let value = std::env::var("NV_MEMO_CHECK").ok();
    let on = memo_check::wanted(value.as_deref(), cfg!(debug_assertions)).unwrap_or_else(|why| {
        report(&why);
        cfg!(debug_assertions)
    });
    memo_check::install(on, report);
    if on {
        fork_log::info!(target: "memo",
            "memo check: on (NV_MEMO_CHECK=0 turns it off): kept answers are made again and compared");
    }
}

/// At the error level: a soak or a sweep fails on an error line and on nothing less.
fn report(line: &str) {
    fork_log::error!(target: "memo", "{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log counts its error lines, which is what the run's exit summary and a sweep go by.
    #[test]
    fn a_report_is_an_error_line_in_the_log() {
        let before = fork_log::counts().0;
        report("memo check: a test's line");
        assert!(fork_log::counts().0 > before);
    }
}
