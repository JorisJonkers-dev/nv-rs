// SPDX-License-Identifier: GPL-3.0-only
//! The play, blend, stop and queue commands on the rig: which game call each makes with which
//! arguments, the defaults kNVSE fills in, the switch it declares and the play it tracks.

use super::*;
use crate::extra::Player;
use crate::test_support::rig::{
    self, calls, calls_of, fa, fl, run, sequence, ACTOR, ANIMATION, MANAGER, PROCESS,
};
use crate::test_support::{n, r, s, set_script_ref};
use fork_catalogue::{covers, ids};

fn state(e: &Engine, seq: u32) -> u32 {
    e.mem.u32(seq + SEQUENCE_STATE)
}

/// Without a group the ease-in is the game's default blend (0.25 s at a multiplier of 1); a
/// group's blend in is in frames at 30 a second, the larger of the destination's and the source's.
#[test]
fn the_default_blend_times_follow_the_groups() {
    let mut e = rig::engine();
    let plain = sequence(&mut e, 0, "a\\plain.kf", None);
    let slow = sequence(&mut e, 1, "a\\slow.kf", Some((3, [0, 15, 0])));
    let out = sequence(&mut e, 2, "a\\out.kf", Some((3, [0, 0, 24])));
    let none = sequence(&mut e, 3, "a\\none.kf", Some((3, [0, 0, 0])));
    assert_eq!(default_blend_time(&mut e, plain, 0), 0.25);
    assert_eq!(default_blend_time(&mut e, slow, 0), 0.5);
    assert_eq!(default_blend_time(&mut e, none, out), 0.8);
    assert_eq!(default_blend_time(&mut e, none, 0), 0.25);
    assert_eq!(ease_out_time(&mut e, out), 0.8);
    // A `noBlend` key: no blend at all.
    crate::text_keys::add_key(&mut e, slow + 0x100, b"noBlend", 0.0);
    assert_eq!(default_blend_time(&mut e, slow, 0), 0.0);
}

/// PlayAnimationPath starts the sequence over with its weight and ease-in; a clamped one is
/// tracked to its end key, a looping one while it plays; it joins the Animation's switch.
#[test]
fn play_animation_path_starts_the_sequence_and_tracks_it() {
    covers(&[ids::extenders::knvse::PLAYANIMATIONPATH]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\wave.kf", Some((3, [0, 6, 0])));
    e.mem.set_u32(seq + 0x24, 2);
    assert_eq!(
        run(&mut e, PLAY_ANIMATION_PATH, &[s("A\\Wave.kf"), n(0)]),
        1.0
    );
    let all = calls();
    let act = calls_of(&all, SEQUENCE_ACTIVATE);
    assert_eq!(act.len(), 1);
    assert_eq!((act[0][0], act[0][1], act[0][2]), (seq, 0, 1));
    assert_eq!((fl(act[0][3]), fl(act[0][4])), (1.0, 0.2));
    assert_eq!(state(&e, seq), crate::switch::EASE_IN);
    assert_ne!(crate::switch::of(&mut e, seq), 0, "declared to the switch");
    let t = e.ext::<State>().times.get(&seq).cloned().unwrap();
    assert_eq!((t.player, t.animation), (Player::ScriptToEnd, ANIMATION));
    // Again while it plays: deactivated at once first.
    assert_eq!(
        run(&mut e, PLAY_ANIMATION_PATH, &[s("a\\wave.kf"), n(0)]),
        1.0
    );
    let all = calls();
    assert_eq!(calls_of(&all, DEACTIVATE_SEQUENCE)[0][..2], [MANAGER, seq]);
    // A looping one: tracked as a script's play.
    let lp = sequence(&mut e, 1, "a\\loop.kf", None);
    assert_eq!(
        run(&mut e, PLAY_ANIMATION_PATH, &[s("a\\loop.kf"), n(0)]),
        1.0
    );
    assert_eq!(e.ext::<State>().times[&lp].player, Player::Script);
    assert_eq!(
        run(&mut e, PLAY_ANIMATION_PATH, &[s("a\\missing.kf"), n(0)]),
        0.0
    );
}

/// While the AI threads run, a non-player actor's play waits for the main loop: the command
/// answers 1, the sequence starts at the next `MainGameLoop`.
#[test]
fn an_operation_off_the_main_thread_waits_for_the_main_loop() {
    covers(&[ids::extenders::knvse::PLAYANIMATIONPATH]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\wave.kf", None);
    rig::QUEUE_3D.with(|q| *q.borrow_mut() = true);
    assert_eq!(
        run(&mut e, PLAY_ANIMATION_PATH, &[s("a\\wave.kf"), n(0)]),
        1.0
    );
    assert_eq!(state(&e, seq), 0, "not yet");
    assert_eq!(e.ext::<State>().queue.len(), 1);
    rig::QUEUE_3D.with(|q| *q.borrow_mut() = false);
    crate::queue::run_queued(&mut e);
    assert_eq!(state(&e, seq), crate::switch::EASE_IN);
    assert!(e.ext::<State>().queue.is_empty());
}

/// ForcePlayIdle queues the idle on the process and plays it with its group flags and 3; a form
/// that is no idle is refused.
#[test]
fn force_play_idle_queues_and_plays_the_idle() {
    covers(&[ids::extenders::knvse::FORCEPLAYIDLE]);
    let mut e = rig::engine();
    let idle = rig::R + 0x6000;
    e.mem.set_u8(idle + 4, 0x48);
    e.mem.set_u32(idle + 0x38, 0x47);
    set_script_ref(&mut e, 1, idle);
    assert_eq!(run(&mut e, FORCE_PLAY_IDLE, &[r(1)]), 1.0);
    let all = calls();
    assert_eq!(
        calls_of(&all, PROCESS_SET_QUEUED_IDLE_FORM),
        vec![vec![PROCESS, idle]]
    );
    assert_eq!(
        calls_of(&all, PLAY_IDLE),
        vec![vec![ANIMATION, idle, ACTOR, 0x07, 3]]
    );
    e.mem.set_u8(idle + 4, 0x28);
    assert_eq!(run(&mut e, FORCE_PLAY_IDLE, &[r(1)]), 0.0);
    assert!(calls().is_empty());
}

/// PlayGroupAlt plays the actor's full group of the base group with the flags (1 by default).
#[test]
fn play_group_alt_plays_the_actors_full_group() {
    covers(&[ids::extenders::knvse::PLAYGROUPALT]);
    let mut e = rig::engine();
    let group = {
        let mut b = vec![];
        b.extend_from_slice(&0x0011u16.to_le_bytes());
        b
    };
    assert_eq!(
        run(&mut e, PLAY_GROUP_ALT, std::slice::from_ref(&group)),
        1.0
    );
    let all = calls();
    assert_eq!(
        calls_of(&all, GET_ACTOR_ANIM_GROUP_ID)[0][..2],
        [ACTOR, 0x11]
    );
    assert_eq!(
        calls_of(&all, PLAY_ANIM_GROUP),
        vec![vec![ANIMATION, 0x311, 1, u32::MAX, u32::MAX]]
    );
    assert_eq!(run(&mut e, PLAY_GROUP_ALT, &[group, n(0)]), 1.0);
    assert_eq!(calls_of(&calls(), PLAY_ANIM_GROUP)[0][2], 0);
}

/// ActivateAnim: the manager activates the sequence with the arguments; by default its own
/// weight and, without blend frames in its group, no ease-in; a time sync path that does not
/// load refuses.
#[test]
fn activate_anim_activates_in_the_manager() {
    covers(&[ids::extenders::knvse::ACTIVATEANIM]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\aim.kf", Some((3, [0, 0, 0])));
    let sync = sequence(&mut e, 1, "a\\sync.kf", None);
    e.mem.set_f32(seq + 0x1c, 0.5);
    assert_eq!(run(&mut e, ACTIVATE_ANIM, &[s("a\\aim.kf")]), 1.0);
    let act = calls_of(&calls(), crate::sequences::ACTIVATE_SEQUENCE);
    assert_eq!(act[0][..4], [MANAGER, seq, 0, 1]);
    assert_eq!((fl(act[0][4]), fl(act[0][5]), act[0][6]), (0.5, 0.0, 0));
    assert_eq!(e.ext::<State>().times[&seq].player, Player::Script);
    let args = [
        s("a\\aim.kf"),
        n(0),
        n(4),
        n(0),
        fa(0.75),
        fa(0.3),
        s("a\\sync.kf"),
    ];
    assert_eq!(run(&mut e, ACTIVATE_ANIM, &args), 1.0);
    let all = calls();
    let d = calls_of(&all, DEACTIVATE_SEQUENCE);
    assert_eq!(
        d,
        vec![vec![MANAGER, seq, 0]],
        "it was animating: cut first"
    );
    let act = calls_of(&all, crate::sequences::ACTIVATE_SEQUENCE);
    assert_eq!(act[0][..4], [MANAGER, seq, 4, 0]);
    assert_eq!((fl(act[0][4]), fl(act[0][5]), act[0][6]), (0.75, 0.3, sync));
    let bad = [
        s("a\\aim.kf"),
        n(0),
        n(0),
        n(1),
        fa(1.0),
        fa(0.0),
        s("a\\x.kf"),
    ];
    assert_eq!(run(&mut e, ACTIVATE_ANIM, &bad), 0.0);
}

/// DeactivateAnim eases the playing sequence out over its group's blend out; an additive one
/// stops adding first; a sequence the actor does not have answers 0.
#[test]
fn deactivate_anim_eases_the_sequence_out() {
    covers(&[ids::extenders::knvse::DEACTIVATEANIM]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\aim.kf", Some((3, [0, 0, 6])));
    let blend = rig::R + 0x7000;
    e.mem.set_u32(seq + 0xc, 1);
    e.mem.set_u32(seq + 0x14, rig::R + 0x7100);
    e.mem.set_u32(rig::R + 0x7100 + 8, blend);
    e.mem.set_u8(blend + 0xc, 0x09);
    crate::additive::init(&mut e, ANIMATION, seq, seq, 0.0, false);
    assert_eq!(run(&mut e, DEACTIVATE_ANIM, &[s("a\\aim.kf")]), 1.0);
    let d = calls_of(&calls(), DEACTIVATE_SEQUENCE);
    assert_eq!(d[0][..2], [MANAGER, seq]);
    assert_eq!(fl(d[0][2]), 0.2);
    assert_eq!(e.mem.u8(blend + 0xc), 0x01, "the additive flag cleared");
    assert_eq!(
        run(&mut e, DEACTIVATE_ANIM, &[s("a\\aim.kf"), fa(0.0)]),
        1.0
    );
    assert_eq!(fl(calls_of(&calls(), DEACTIVATE_SEQUENCE)[0][2]), 0.0);
    assert_eq!(run(&mut e, DEACTIVATE_ANIM, &[s("a\\none.kf")]), 0.0);
}

/// CrossFadeAnims: the source's manager cross-fades to the destination with its weight over the
/// default blend; both join the switch.
#[test]
fn cross_fade_anims_cross_fades_and_declares_both() {
    covers(&[ids::extenders::knvse::CROSSFADEANIMS]);
    let mut e = rig::engine();
    let from = sequence(&mut e, 0, "a\\from.kf", Some((3, [0, 0, 9])));
    let to = sequence(&mut e, 1, "a\\to.kf", Some((3, [0, 3, 0])));
    e.mem.set_u32(from + 0x44, 1);
    assert_eq!(
        run(&mut e, CROSS_FADE_ANIMS, &[s("a\\from.kf"), s("a\\to.kf")]),
        1.0
    );
    let c = calls_of(&calls(), CROSS_FADE);
    assert_eq!(c[0][..3], [MANAGER, from, to]);
    assert_eq!(fl(c[0][3]), 0.3);
    assert_eq!((c[0][4], c[0][5], fl(c[0][6]), c[0][7]), (0, 1, 1.0, 0));
    let id = crate::switch::of(&mut e, from);
    assert!(id != 0 && id == crate::switch::of(&mut e, to), "one switch");
    assert_eq!(
        run(&mut e, CROSS_FADE_ANIMS, &[s("a\\from.kf"), s("a\\x.kf")]),
        0.0
    );
}

/// BlendToAnimFromPose blends from the pose into the sequence at the destination frame.
#[test]
fn blend_to_anim_from_pose_blends_from_the_pose() {
    covers(&[ids::extenders::knvse::BLENDTOANIMFROMPOSE]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\to.kf", None);
    let args = [s("a\\to.kf"), n(0), fa(0.4), fa(2.0), n(3)];
    assert_eq!(run(&mut e, BLEND_TO_ANIM_FROM_POSE, &args), 1.0);
    let b = calls_of(&calls(), BLEND_FROM_POSE);
    assert_eq!(b[0][..2], [MANAGER, seq]);
    assert_eq!(
        (fl(b[0][2]), fl(b[0][3]), b[0][4], b[0][5]),
        (2.0, 0.4, 3, 0)
    );
    assert_eq!(state(&e, seq), crate::switch::TRANS_DEST);
    assert_eq!(
        run(&mut e, BLEND_TO_ANIM_FROM_POSE, &[s("a\\none.kf")]),
        0.0
    );
}

/// BlendToAnim starts the blend at once with each sequence's weight by default.
#[test]
fn blend_to_anim_starts_the_blend() {
    covers(&[ids::extenders::knvse::BLENDTOANIM]);
    let mut e = rig::engine();
    let from = sequence(&mut e, 0, "a\\from.kf", None);
    let to = sequence(&mut e, 1, "a\\to.kf", None);
    e.mem.set_f32(to + 0x1c, 0.5);
    assert_eq!(
        run(&mut e, BLEND_TO_ANIM, &[s("a\\from.kf"), s("a\\to.kf")]),
        1.0
    );
    let b = calls_of(&calls(), START_BLEND);
    assert_eq!(b[0][..2], [from, to]);
    assert_eq!((fl(b[0][2]), fl(b[0][3]), b[0][4]), (0.25, 0.0, 0));
    assert_eq!((fl(b[0][5]), fl(b[0][6]), b[0][7]), (1.0, 0.5, 0));
    assert_eq!(
        run(&mut e, BLEND_TO_ANIM, &[s("a\\x.kf"), s("a\\to.kf")]),
        0.0
    );
}

/// QueueNextAnim queues a sequence of a group; IsAnimQueued sees it; the group's next start
/// plays it in place of the game's and takes it off the queue.
#[test]
fn a_queued_sequence_plays_at_its_groups_next_start() {
    covers(&[
        ids::extenders::knvse::QUEUENEXTANIM,
        ids::extenders::knvse::ISANIMQUEUED,
    ]);
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\next.kf", Some((0x0312, [0, 0, 0])));
    sequence(&mut e, 1, "a\\plain.kf", None);
    assert_eq!(run(&mut e, IS_ANIM_QUEUED, &[s("a\\next.kf")]), 0.0);
    assert_eq!(run(&mut e, QUEUE_NEXT_ANIM, &[s("a\\next.kf")]), 1.0);
    assert_eq!(
        run(&mut e, QUEUE_NEXT_ANIM, &[s("a\\plain.kf")]),
        0.0,
        "no group"
    );
    assert_eq!(run(&mut e, IS_ANIM_QUEUED, &[s("A\\Next.kf")]), 1.0);
    assert_eq!(
        crate::test_support::play(&mut e, ANIMATION, 0x0311, 2),
        crate::test_support::GAME_SEQUENCE,
        "another group"
    );
    assert_eq!(crate::test_support::play(&mut e, ANIMATION, 0x0312, 2), seq);
    assert_eq!(run(&mut e, IS_ANIM_QUEUED, &[s("a\\next.kf")]), 0.0);
    assert_eq!(
        crate::test_support::play(&mut e, ANIMATION, 0x0312, 2),
        crate::test_support::GAME_SEQUENCE
    );
}
