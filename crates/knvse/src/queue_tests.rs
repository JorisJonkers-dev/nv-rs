// SPDX-License-Identifier: GPL-3.0-only
//! The operations' queue: at once while the AI threads do not run, else after the main loop's
//! message, once each, the actor looked up again then.

use super::*;
use crate::test_support::rig::{self, ACTOR, ACTOR_ID};
use std::sync::atomic::{AtomicU32, Ordering};

static RAN: AtomicU32 = AtomicU32::new(0);

fn op() -> Op {
    Box::new(|e: &mut Engine| {
        RAN.fetch_add(1, Ordering::Relaxed);
        f64::from(actor_by_id(e, ACTOR_ID) == ACTOR) + 1.0
    })
}

#[test]
fn an_operation_runs_at_once_or_after_the_main_loop() {
    let mut e = rig::engine();
    let a = CommandArgs::new(&[0, 0, ACTOR, 0, 0, 0, crate::test_support::RESULT, 0]);
    RAN.store(0, Ordering::Relaxed);
    run_or_queue(&mut e, ACTOR, &a, op());
    assert_eq!(
        e.mem.f64(crate::test_support::RESULT),
        2.0,
        "its own result"
    );
    rig::QUEUE_3D.with(|q| *q.borrow_mut() = true);
    run_or_queue(&mut e, ACTOR, &a, op());
    assert_eq!(e.mem.f64(crate::test_support::RESULT), 1.0);
    assert_eq!(RAN.load(Ordering::Relaxed), 1);
    nvse::plugins::dispatch(&mut e, nvse::plugins::msg::MAIN_GAME_LOOP, 0, 0);
    assert_eq!(RAN.load(Ordering::Relaxed), 2);
    run_queued(&mut e);
    assert_eq!(RAN.load(Ordering::Relaxed), 2, "once");
    assert_eq!(actor_by_id(&mut e, 7), 0);
}
