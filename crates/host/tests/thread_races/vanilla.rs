//! The original (no row) with real OS threads meeting in the scrap-heap map and at the face-gen lock
//! (`support.rs`): how often the races strike, reported and not required (a race need not strike in
//! a given run). The helpers' pool is one per process, so the test runs in a process of its own
//! (`in_own_process!`).

use crate::support;
use std::time::Duration;

#[test]
fn threads_meeting_in_the_original_are_counted() {
    in_own_process!();
    if let Some(counts) = support::run(false, 20_000, 100_000, Duration::from_secs(20)) {
        assert!(counts.rounds > 0);
    }
}
