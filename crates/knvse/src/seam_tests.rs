// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use crate::registry::{File, Ident, Source};
use crate::test_support::{engine_as, kf_file, play, playing, refs, started, GAME_SEQUENCE, WORLD};
use nvse::plugins::{dispatch, msg};

const PLAYER: u32 = 0x0303_9000;
const NPC: u32 = 0x0303_9100;
const NPC_BASE: u32 = 0x0303_9200;
const FIRST: u32 = 0x0303_a000;
const THIRD: u32 = 0x0303_a200;
const NPC_ANIMATION: u32 = 0x0303_a400;
const NO_ACTOR: u32 = 0x0303_a600;
const MANAGER: u32 = 0x0303_b000;
const OTHER_MANAGER: u32 = 0x0303_b100;
const PLAYER_ID: u32 = 0x14;
const NPC_ID: u32 = 0x0010_0abc;
const NPC_BASE_ID: u32 = 0x0010_0abd;
const FORWARD: u16 = 0x0003;
const LAMBDA: u32 = 0x0303_c000;
const LAMBDA_2: u32 = 0x0303_c100;

/// The player (first- and third-person animations), an NPC (a male NPC base form) with one
/// animation, an animation of no actor; each animation with a controller manager.
fn engine(on: bool) -> Engine {
    let mut e = engine_as(on);
    e.set_global(PLAYER_SINGLETON, PLAYER);
    e.mem.set_u32(PLAYER + FORM_ID, PLAYER_ID);
    e.mem.set_u32(NPC + FORM_ID, NPC_ID);
    e.mem.set_u32(NPC + 0x20, NPC_BASE);
    e.mem.set_u8(NPC_BASE + FORM_TYPE, FORM_TYPE_NPC);
    e.mem.set_u32(NPC_BASE + FORM_ID, NPC_BASE_ID);
    e.mem.set_u32(FIRST + ANIMATION_ACTOR, PLAYER);
    e.mem.set_u32(THIRD + ANIMATION_ACTOR, PLAYER);
    e.mem.set_u32(NPC_ANIMATION + ANIMATION_ACTOR, NPC);
    for animation in [FIRST, THIRD, NPC_ANIMATION, NO_ACTOR] {
        e.mem.set_u32(animation + ANIMATION_MANAGER, MANAGER);
    }
    e.register(PLAYER_GET_ANIMATION, |_, a| Ret {
        eax: if a[1] == 1 { FIRST } else { THIRD },
        ..Ret::default()
    });
    e
}

fn ask(e: &mut Engine, animation: u32, group: u16) -> Option<u32> {
    e.site(0x0049_48c0, &[animation, u32::from(group), 4])
}

fn source(ident: Ident) -> Source {
    Source {
        ident: Some(ident),
        ..Source::default()
    }
}

/// Registers the files (`forward*` names are the Forward group) for `source`, third person.
fn put(e: &mut Engine, source: &Source, paths: &[&str]) -> usize {
    put_as(e, source, paths, false)
}

fn put_as(e: &mut Engine, source: &Source, paths: &[&str], first_person: bool) -> usize {
    let files: Vec<File> = paths
        .iter()
        .map(|p| File {
            path: p.as_bytes().to_vec(),
            first_person,
        })
        .collect();
    crate::register(e, source, &files, true)
}

/// The model the sequence that answered was built from (`[block, group, source]`).
fn built() -> Vec<[u32; 3]> {
    WORLD.with(|w| w.borrow().built.clone())
}

fn holds(scripts: &[u32]) {
    CONDITIONS.with(|c| c.borrow_mut().1 = scripts.to_vec());
}

/// The model of the sequence `answer` (the constructor stand-in answers the block).
fn model_of(answer: u32) -> u32 {
    built()
        .iter()
        .find(|b| b[0] == answer)
        .map(|b| b[2] - 0x80)
        .unwrap()
}

#[test]
fn the_seam_answers_nothing_while_no_set_is_registered_or_the_plugin_is_off() {
    let mut e = engine(true);
    assert_eq!(ask(&mut e, NPC_ANIMATION, FORWARD), None);
    let mut off = engine(false);
    kf_file(&mut off, 1, "a\\_male\\forward.kf", FORWARD);
    put(
        &mut off,
        &source(Ident::EVERYONE),
        &["a\\_male\\forward.kf"],
    );
    assert_eq!(ask(&mut off, NPC_ANIMATION, FORWARD), None, "no handler");
}

/// A set for the NPC's form plays for that NPC only, third person; every actor's plays for the
/// player too; the player's first-person animation asks the first-person sets.
#[test]
fn the_set_of_the_actor_and_person_answers() {
    let mut e = engine(true);
    let npc = kf_file(&mut e, 1, "n\\_male\\forward.kf", FORWARD);
    let every = kf_file(&mut e, 2, "e\\_male\\forward.kf", FORWARD);
    let first = kf_file(&mut e, 3, "f\\_1stperson\\forward.kf", FORWARD);
    put(
        &mut e,
        &source(Ident::form(NPC_ID)),
        &["n\\_male\\forward.kf"],
    );
    put(&mut e, &source(Ident::EVERYONE), &["e\\_male\\forward.kf"]);
    put_as(
        &mut e,
        &source(Ident::EVERYONE),
        &["f\\_1stperson\\forward.kf"],
        true,
    );
    let a = ask(&mut e, NPC_ANIMATION, FORWARD).unwrap();
    assert_eq!(model_of(a), npc);
    let b = ask(&mut e, THIRD, FORWARD).unwrap();
    assert_eq!(model_of(b), every);
    let c = ask(&mut e, FIRST, FORWARD).unwrap();
    assert_eq!(model_of(c), first);
    assert_eq!(ask(&mut e, NO_ACTOR, FORWARD), None);
    assert_eq!(ask(&mut e, NPC_ANIMATION, 0x0004), None, "another group");
    // The registry kept no model of the registration; the seam keeps one per model and one per
    // sequence.
    assert_eq!(refs(&e, npc), 2);
}

/// The NPC's base form, then the NPC's mod, then every actor's: a set whose condition is false is
/// passed over for the next.
#[test]
fn candidates_are_tried_in_order_and_conditions_pass_them_over() {
    let mut e = engine(true);
    let base = kf_file(&mut e, 1, "b\\_male\\forward.kf", FORWARD);
    let module = kf_file(&mut e, 2, "m\\_male\\forward.kf", FORWARD);
    let mut s = source(Ident::form(NPC_BASE_ID));
    s.condition = LAMBDA;
    put(&mut e, &s, &["b\\_male\\forward.kf"]);
    put(
        &mut e,
        &source(Ident::module(0x00)),
        &["m\\_male\\forward.kf"],
    );
    holds(&[LAMBDA]);
    assert_eq!(model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()), base);
    holds(&[]);
    assert_eq!(
        model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()),
        module
    );
    assert_eq!(
        CONDITIONS.with(|c| c.borrow().0.clone()),
        [(LAMBDA, NPC), (LAMBDA, NPC)]
    );
}

/// A JSON condition text is compiled on first use and kept; one that does not compile keeps its
/// set from ever playing and is reported.
#[test]
fn a_condition_text_is_compiled_once_and_a_failed_one_never_plays() {
    let mut e = engine(true);
    kf_file(&mut e, 1, "a\\_male\\forward.kf", FORWARD);
    kf_file(&mut e, 2, "b\\_male\\forward.kf", FORWARD);
    COMPILED.with(|c| c.borrow_mut().push((b"IsFemale".to_vec(), LAMBDA_2)));
    let mut good = source(Ident::EVERYONE);
    good.condition_text = b"IsFemale".to_vec();
    let mut bad = source(Ident::EVERYONE);
    bad.condition_text = b"Nonsense ==".to_vec();
    put(&mut e, &good, &["a\\_male\\forward.kf"]);
    put(&mut e, &bad, &["b\\_male\\forward.kf"]);
    holds(&[LAMBDA_2]);
    assert!(ask(&mut e, NPC_ANIMATION, FORWARD).is_some());
    let r = &e.ext::<State>().registry;
    let sets: Vec<_> = r.stack(false, Ident::EVERYONE, FORWARD).to_vec();
    assert_eq!(r.set(sets[0]).condition, LAMBDA_2);
    assert!(r.set(sets[1]).condition_failed);
    assert_eq!(r.problems.len(), 1);
}

/// `male` and `female` folders follow the NPC base's flag; `human` is NPCs and the player.
#[test]
fn folder_conditions_follow_the_actor() {
    let mut e = engine(true);
    kf_file(&mut e, 1, "a\\_male\\female\\forward.kf", FORWARD);
    let male = kf_file(&mut e, 2, "a\\_male\\male\\forward.kf", FORWARD);
    put(
        &mut e,
        &source(Ident::EVERYONE),
        &["a\\_male\\male\\forward.kf", "a\\_male\\female\\forward.kf"],
    );
    assert_eq!(model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()), male);
    assert!(matches_folder(&mut e, NPC, FolderCondition::Human));
    assert!(matches_folder(&mut e, PLAYER, FolderCondition::Human));
    e.mem.set_u8(NPC_BASE + 0x34, 1);
    assert!(matches_folder(&mut e, NPC, FolderCondition::Female));
    assert!(!matches_folder(&mut e, NPC, FolderCondition::Male));
}

/// A set of several files plays a random one (the game's random number), an ordered set each in
/// turn.
#[test]
fn variants_are_random_or_in_order() {
    let mut e = engine(true);
    let one = kf_file(&mut e, 1, "a\\_male\\forward1.kf", FORWARD);
    let two = kf_file(&mut e, 2, "a\\_male\\forward2.kf", FORWARD);
    put(
        &mut e,
        &source(Ident::EVERYONE),
        &["a\\_male\\forward1.kf", "a\\_male\\forward2.kf"],
    );
    WORLD.with(|w| w.borrow_mut().random = vec![1, 0]);
    assert_eq!(model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()), two);
    assert_eq!(model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()), one);

    let mut e = engine(true);
    let a = kf_file(&mut e, 1, "o\\_male\\forward_order_a.kf", FORWARD);
    let b = kf_file(&mut e, 2, "o\\_male\\forward_order_b.kf", FORWARD);
    put(
        &mut e,
        &source(Ident::EVERYONE),
        &[
            "o\\_male\\forward_order_b.kf",
            "o\\_male\\forward_order_a.kf",
        ],
    );
    let order: Vec<u32> = (0..3)
        .map(|_| model_of(ask(&mut e, NPC_ANIMATION, FORWARD).unwrap()))
        .collect();
    assert_eq!(order, [a, b, a]);
}

/// A base group's set registered with `matchBaseAnimGroup` plays for every variant of the group.
#[test]
fn a_base_group_set_can_match_every_variant() {
    let mut e = engine(true);
    let base = kf_file(&mut e, 1, "a\\_male\\forward.kf", FORWARD);
    kf_file(&mut e, 2, "a\\_male\\1hpforward.kf", 0x0303);
    let mut s = source(Ident::EVERYONE);
    s.match_base = true;
    put(&mut e, &s, &["a\\_male\\forward.kf"]);
    put(
        &mut e,
        &source(Ident::EVERYONE),
        &["a\\_male\\1hpforward.kf"],
    );
    assert_eq!(model_of(ask(&mut e, NPC_ANIMATION, 0x0303).unwrap()), base);
}

/// One sequence per animation and model; a rebuilt manager or a torn-down animation forgets it.
#[test]
fn a_sequence_is_made_once_per_animation_and_manager() {
    let mut e = engine(true);
    let kf = kf_file(&mut e, 1, "a\\_male\\forward.kf", FORWARD);
    put(&mut e, &source(Ident::EVERYONE), &["a\\_male\\forward.kf"]);
    let first = ask(&mut e, NPC_ANIMATION, FORWARD);
    assert_eq!(ask(&mut e, NPC_ANIMATION, FORWARD), first);
    assert_eq!(built().len(), 1);
    e.site(0x0048_ffd0, &[NPC_ANIMATION]);
    assert_eq!(refs(&e, kf), 1, "the model kept by path only");
    e.mem
        .set_u32(NPC_ANIMATION + ANIMATION_MANAGER, OTHER_MANAGER);
    assert!(ask(&mut e, NPC_ANIMATION, FORWARD).is_some());
    assert_eq!(built().len(), 2);
    e.site(0x0048_fb50, &[NPC_ANIMATION]);
    assert_eq!(e.ext::<State>().cache.len(), 0);
}

/// A file that does not load answers nothing and is not tried again for that animation.
#[test]
fn a_file_that_does_not_load_gives_the_games_own_sequence() {
    let mut e = engine(true);
    kf_file(&mut e, 1, "a\\_male\\forward.kf", FORWARD);
    put(&mut e, &source(Ident::EVERYONE), &["a\\_male\\forward.kf"]);
    WORLD.with(|w| w.borrow_mut().files.clear());
    assert_eq!(ask(&mut e, NPC_ANIMATION, FORWARD), None);
    assert!(e.ext::<State>().anims[&NPC_ANIMATION]
        .failed
        .contains(b"a\\_male\\forward.kf".as_slice()));
}

/// A group started with a polled set among its candidates is resolved again each frame and
/// started again when the set changes; the watch ends with the group.
#[test]
fn polled_conditions_switch_the_playing_group() {
    let mut e = engine(true);
    kf_file(&mut e, 1, "a\\_male\\forward.kf", FORWARD);
    let mut s = source(Ident::EVERYONE);
    s.condition = LAMBDA;
    s.poll = true;
    put(&mut e, &s, &["a\\_male\\forward.kf"]);
    holds(&[]);
    assert_eq!(play(&mut e, NPC_ANIMATION, FORWARD, 0), GAME_SEQUENCE);
    started();
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    assert!(started().is_empty(), "nothing changed");
    holds(&[LAMBDA]);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    assert_eq!(started(), [[NPC_ANIMATION, u32::from(FORWARD), 0]]);
    assert_ne!(playing(&e, NPC_ANIMATION, 0), GAME_SEQUENCE);
    holds(&[]);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    assert_eq!(playing(&e, NPC_ANIMATION, 0), GAME_SEQUENCE);
    e.mem.set_u16(NPC_ANIMATION + 0x4c, 0x00ff);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    assert_eq!(e.ext_free::<crate::Active>().watched(), 0);
}
