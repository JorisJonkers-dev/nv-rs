// SPDX-License-Identifier: GPL-3.0-only
//! The real-thread job hand-offs repeated many times in one run, in the frame's order: the scene
//! update posted to `nv-scene` runs beside main and is joined before main reads its words, then the
//! late AI body runs on a pool helper while main waits (nv-rs#950, nv-rs#940, the race campaign of
//! docs/fork/SCENE-JOBS.md and docs/fork/LATE-AI-JOBS.md). Each round checks both directions of each
//! hand-off: the job reads what main wrote before the post, and main reads what the job wrote after
//! the join. A lost wake-up hangs the run, a missing ordering shows a stale word. One scene helper
//! and one pool per process, so the test runs in a process of its own (`in_own_process!`).
//!
//! `NV_STRESS_ROUNDS` sets the rounds (2000 by default).

use engine_core::late_ai::{self, LateAiBody};
use engine_core::real_threads::{self, on_scene_helper};
use engine_core::{args, Engine, Ptr, Ret};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// Main's word for the round, written before the scene post.
const ROUND: u32 = 0x0300_0000;
/// The scene update's answer: the round it read, doubled, plus one.
const SCENE_ANSWER: u32 = 0x0300_0004;
/// Main's word written while the scene update runs (the update must not read it).
const MAIN_BESIDE: u32 = 0x0300_0008;
/// The late body's answer: the round and the scene answer it read, summed.
const LATE_ANSWER: u32 = 0x0300_000c;
/// A block the scene update fills with the round, word by word, while main fills its own.
const SCENE_BLOCK: u32 = 0x0300_1000;
const MAIN_BLOCK: u32 = 0x0300_2000;
const BLOCK_WORDS: u32 = 256;

/// The late task the body calls (an address of the late AI tasks, as in `late_ai_real`).
const TASK: u32 = 0x0096_c240;
const OWNER: Ptr = Ptr::new(0x011e_0e80);

/// Rounds where the helper's view of a word was not the one main published.
static STALE: AtomicU32 = AtomicU32::new(0);
/// Rounds the scene update ran on a thread other than `nv-scene`.
static OFF_HELPER: AtomicU32 = AtomicU32::new(0);
/// Rounds the late body ran on a pool helper.
static LATE_ON_HELPER: AtomicU32 = AtomicU32::new(0);

fn rounds() -> u32 {
    std::env::var("NV_STRESS_ROUNDS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(2000)
}

fn late_task(e: &mut Engine, _: &[u32]) -> Ret {
    if std::thread::current()
        .name()
        .is_some_and(|n| n.starts_with("render helper"))
    {
        LATE_ON_HELPER.fetch_add(1, SeqCst);
    }
    let round = e.mem.u32(ROUND);
    let scene = e.mem.u32(SCENE_ANSWER);
    if scene != round.wrapping_mul(2).wrapping_add(1) {
        STALE.fetch_add(1, SeqCst);
    }
    e.mem.set_u32(LATE_ANSWER, round.wrapping_add(scene));
    Ret::default()
}

fn late_body(e: &mut Engine, this: Ptr) {
    e.call(TASK, &args![this.addr()]);
}

#[test]
fn the_scene_and_late_jobs_hand_their_words_over_in_every_round() {
    in_own_process!();
    let mut e = Engine::new();
    e.start_real_clock();
    e.map(ROUND, 0x3000);
    e.register(TASK, late_task);
    real_threads::start(&mut e).expect("real threads on");
    real_threads::scene_jobs_set_for_tests(true);
    late_ai::set_on_for_test(true);

    let rounds = rounds();
    for round in 1..=rounds {
        e.mem.set_u32(ROUND, round);
        let posted = real_threads::post_scene(
            &mut e,
            Box::new(|e| {
                if !on_scene_helper() {
                    OFF_HELPER.fetch_add(1, SeqCst);
                }
                let round = e.mem.u32(ROUND);
                for k in 0..BLOCK_WORDS {
                    e.mem.set_u32(SCENE_BLOCK + 4 * k, round);
                }
                e.mem
                    .set_u32(SCENE_ANSWER, round.wrapping_mul(2).wrapping_add(1));
            }),
        );
        assert!(posted, "round {round}: the scene job was refused");
        // Main's own work beside the update, on words the update does not touch.
        e.mem.set_u32(MAIN_BESIDE, round);
        for k in 0..BLOCK_WORDS {
            e.mem.set_u32(MAIN_BLOCK + 4 * k, round);
        }
        assert!(
            real_threads::join_scene(&mut e),
            "round {round}: no job to join"
        );
        assert_eq!(
            e.mem.u32(SCENE_ANSWER),
            round * 2 + 1,
            "round {round}: main read a stale scene answer after the join"
        );
        for k in 0..BLOCK_WORDS {
            assert_eq!(
                e.mem.u32(SCENE_BLOCK + 4 * k),
                round,
                "round {round}: word {k} of the update's block is stale after the join"
            );
            assert_eq!(e.mem.u32(MAIN_BLOCK + 4 * k), round);
        }

        late_ai::update(&mut e, OWNER, late_body as LateAiBody);
        assert!(
            !late_ai::posted(),
            "round {round}: a late job was left posted"
        );
        assert_eq!(
            e.mem.u32(LATE_ANSWER),
            round + round * 2 + 1,
            "round {round}: main read a stale late answer after the fork"
        );
    }
    assert_eq!(STALE.load(SeqCst), 0, "a helper read a stale word");
    assert_eq!(OFF_HELPER.load(SeqCst), 0, "a scene job ran off its helper");
    assert_eq!(
        LATE_ON_HELPER.load(SeqCst),
        rounds,
        "a late body ran on main"
    );
    assert!(!real_threads::scene_posted());
}
