// SPDX-License-Identifier: GPL-3.0-only
//! A test that needs a process of its own (a helper or a pool that is one per process, a
//! process-wide switch) inside a test binary that holds several tests (docs/fork/TESTING.md, "Unit
//! tests and integration tests"). The test's first line is `in_own_process!();`: run by the test
//! harness, the test starts this binary again with `--exact <its name>` and checks the child's
//! result; in that child, the body runs. Children run one at a time, so each test meets the machine
//! as it did when it was a test binary of its own and the binaries ran one after another.
//!
//! A test file pulls it in with
//! `#[macro_use] #[path = "<up to the repository>/scripts/fork/own_process.rs"] mod own_process;`
//! before its other modules (`crates/engine-core/tests/fork_seams/main.rs`,
//! `crates/host/tests/thread_races/main.rs`).

use std::process::Command;
use std::sync::Mutex;

/// The variable that names the one test a child runs.
const CHILD: &str = "NV_OWN_PROCESS_TEST";

/// One child at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The first line of a test that needs a process of its own: in the harness's process it runs the
/// test in a child and returns from the test; in the child it does nothing, so the body runs.
macro_rules! in_own_process {
    () => {{
        fn here() {}
        if crate::own_process::ran_in_child(std::any::type_name_of_val(&here)) {
            return;
        }
    }};
}

/// `here` is the type name of a function item declared inside the test
/// (`<crate>::<module>::<test>::here`). In the child: false. Otherwise: runs the child, panics with
/// its output when it fails or ran no test, and returns true.
pub fn ran_in_child(here: &str) -> bool {
    let name = test_name(here);
    if std::env::var(CHILD).as_deref() == Ok(name.as_str()) {
        return false;
    }
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", &name, "--nocapture"])
        .env(CHILD, &name)
        .output()
        .expect("the child ran");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // The child's lines, as the test printed them when it was a binary of its own (shown with
    // `--nocapture`, which the private run's gate counts read).
    print!("{stdout}");
    eprint!("{stderr}");
    assert!(
        out.status.success(),
        "{name} failed in its own process ({}):\n{stdout}{stderr}",
        out.status
    );
    // A wrong name runs no test and still exits 0.
    assert!(
        stdout.contains("1 passed"),
        "{name}: the child ran no test:\n{stdout}"
    );
    true
}

/// libtest's name of the test: its path without the crate's name.
fn test_name(here: &str) -> String {
    let path = here
        .strip_suffix("::here")
        .expect("a function item named `here`");
    path.split_once("::")
        .map_or(path, |(_, rest)| rest)
        .to_string()
}
