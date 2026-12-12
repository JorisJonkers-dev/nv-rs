// SPDX-License-Identifier: GPL-3.0-only
use super::*;

const IDLE: u16 = 0x0000;
const AIM: u16 = 0x0311;
const WEAPON: u32 = 0x0100_0abc;
const ACTOR: u32 = 0x0200_0001;

/// Groups by file name for the tests: `idle*` Idle, `aim*` Aim.
fn group_of(path: &[u8]) -> u16 {
    let s = names::stem(path);
    if s.starts_with(b"idle") {
        IDLE
    } else if s.starts_with(b"aim") {
        AIM
    } else {
        INVALID_GROUP
    }
}

fn files(paths: &[&str]) -> Vec<File> {
    paths
        .iter()
        .map(|p| File {
            path: p.as_bytes().to_vec(),
            first_person: false,
        })
        .collect()
}

fn source(ident: Ident) -> Source {
    Source {
        ident: Some(ident),
        ..Source::default()
    }
}

fn reg(r: &mut Registry, s: &Source, paths: &[&str]) -> usize {
    r.register(s, &files(paths), true, &mut group_of)
}

fn paths(r: &Registry, id: SetId) -> Vec<String> {
    r.set(id)
        .anims
        .iter()
        .map(|a| String::from_utf8(a.path.clone()).unwrap())
        .collect()
}

/// Files of one group in one batch are the variants of one set, lower case; a file whose group
/// is unknown is left out; a custom group file belongs to no set.
#[test]
fn one_batch_makes_one_set_per_group() {
    let mut r = Registry::default();
    let n = reg(
        &mut r,
        &source(Ident::form(WEAPON)),
        &[
            "W\\_male\\Idle1.kf",
            "w\\_male\\aim.kf",
            "w\\_male\\idle2.kf",
            "w\\_male\\jump.kf",
            "w\\_male\\idle__wave.kf",
        ],
    );
    assert_eq!(n, 4);
    let idle = r.stack(false, Ident::form(WEAPON), IDLE);
    assert_eq!(idle.len(), 1);
    assert_eq!(
        paths(&r, idle[0]),
        ["w\\_male\\idle1.kf", "w\\_male\\idle2.kf"]
    );
    assert_eq!(r.stack(false, Ident::form(WEAPON), AIM).len(), 1);
    assert!(r.has_group(false, IDLE) && !r.has_group(true, IDLE));
    assert_eq!(
        r.custom_group_paths(b"w\\_male"),
        [b"w\\_male\\idle__wave.kf".to_vec()]
    );
}

/// A new folder condition starts a new set; names say order, partial, ammo swap and additive.
#[test]
fn folder_conditions_and_names_shape_the_sets() {
    let mut r = Registry::default();
    reg(
        &mut r,
        &source(Ident::EVERYONE),
        &[
            "a\\_male\\idle_order_2.kf",
            "a\\_male\\idle_order_1.kf",
            "a\\_male\\idle_additive.kf",
            "a\\_male\\mod1\\idle.kf",
        ],
    );
    let stack = r.stack(false, Ident::EVERYONE, IDLE).to_vec();
    assert_eq!(stack.len(), 2);
    let base = r.set(stack[0]);
    assert!(base.has_order);
    assert_eq!(
        paths(&r, stack[0]),
        ["a\\_male\\idle_order_1.kf", "a\\_male\\idle_order_2.kf"],
        "ordered by name"
    );
    assert_eq!(base.additive, b"a\\_male\\idle_additive.kf");
    assert_eq!(r.set(stack[1]).folder, FolderCondition::Mod1);
}

/// Registering a file again enables its set and moves it on top; disabling disables the set.
#[test]
fn registering_again_moves_the_set_on_top_and_disabling_disables_it() {
    let mut r = Registry::default();
    let s = source(Ident::EVERYONE);
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    reg(&mut r, &s, &["b\\_male\\idle.kf"]);
    let first = r.stack(false, Ident::EVERYONE, IDLE)[0];
    assert_eq!(
        r.stack(false, Ident::EVERYONE, IDLE)[1],
        first + 1,
        "b on top"
    );
    let g = r.generation();
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    assert_eq!(
        *r.stack(false, Ident::EVERYONE, IDLE).last().unwrap(),
        first,
        "a on top again"
    );
    assert_ne!(r.generation(), g);
    assert_eq!(
        r.register(&s, &files(&["A\\_male\\IDLE.kf"]), false, &mut group_of),
        1
    );
    assert!(!r.set(first).is_enabled());
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    assert!(r.set(first).is_enabled());
    assert_eq!(
        r.register(&s, &files(&["c\\_male\\idle.kf"]), false, &mut group_of),
        0
    );
}

/// Another condition replaces the set with a copy in its place (a retired copy with that condition
/// is reused); the override folders keep their first condition.
#[test]
fn a_new_condition_replaces_the_set_unless_conditions_are_kept() {
    let mut r = Registry::default();
    let mut s = source(Ident::EVERYONE);
    s.condition = 7;
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    let old = r.stack(false, Ident::EVERYONE, IDLE)[0];
    s.condition = 8;
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    let new = r.stack(false, Ident::EVERYONE, IDLE)[0];
    assert_ne!(new, old);
    assert!(r.set(old).disabled && !r.set(new).disabled);
    assert_eq!(r.set(new).condition, 8);
    s.condition = 7;
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    assert_eq!(
        r.stack(false, Ident::EVERYONE, IDLE)[0],
        old,
        "the retired copy comes back"
    );
    assert!(r.set(old).is_enabled());
    s.condition = 9;
    s.keep_condition = true;
    reg(&mut r, &s, &["a\\_male\\idle.kf"]);
    assert_eq!(r.set(r.stack(false, Ident::EVERYONE, IDLE)[0]).condition, 7);
}

/// The actor's reference, weapon, base form, race and actor base, each once, then their mods,
/// then every actor's, each stack from the top.
#[test]
fn candidates_go_from_the_actor_to_everyone() {
    let mut r = Registry::default();
    reg(&mut r, &source(Ident::EVERYONE), &["e\\_male\\idle.kf"]);
    reg(&mut r, &source(Ident::module(2)), &["m\\_male\\idle.kf"]);
    reg(&mut r, &source(Ident::form(WEAPON)), &["w\\_male\\idle.kf"]);
    reg(&mut r, &source(Ident::form(ACTOR)), &["r\\_male\\idle.kf"]);
    reg(&mut r, &source(Ident::form(ACTOR)), &["r2\\_male\\idle.kf"]);
    let identity = Identity {
        actor: ACTOR,
        weapon: WEAPON,
        base_form: ACTOR,
        race: 0,
        actor_base: ACTOR,
    };
    let got: Vec<String> = r
        .candidates(&identity, false, IDLE)
        .into_iter()
        .map(|id| paths(&r, id)[0].clone())
        .collect();
    assert_eq!(
        got,
        [
            "r2\\_male\\idle.kf",
            "r\\_male\\idle.kf",
            "w\\_male\\idle.kf",
            "m\\_male\\idle.kf",
            "e\\_male\\idle.kf"
        ]
    );
    assert!(
        r.candidates(&identity, true, IDLE).is_empty(),
        "first person has its own stacks"
    );
}

#[test]
fn a_form_is_disabled_copied_and_everything_cleared() {
    let mut r = Registry::default();
    let mut s = source(Ident::form(WEAPON));
    s.condition = 5;
    reg(
        &mut r,
        &s,
        &[
            "w\\_male\\idle1.kf",
            "w\\_male\\idle2.kf",
            "w\\_male\\aim.kf",
        ],
    );
    assert!(r.copy_form(WEAPON, ACTOR, &mut group_of));
    let copied = r.stack(false, Ident::form(ACTOR), IDLE);
    assert_eq!(copied.len(), 1);
    assert_eq!(paths(&r, copied[0]).len(), 2);
    assert_eq!(r.set(copied[0]).condition, 5);
    assert!(r.disable_form(WEAPON));
    assert!(!r
        .set(r.stack(false, Ident::form(WEAPON), IDLE)[0])
        .is_enabled());
    assert!(!r.disable_form(0x1234));
    assert!(!r.clear().is_empty());
    assert!(r.is_empty() && !r.has_group(false, IDLE));
}

#[test]
fn a_poll_flag_is_kept_and_form_paths_follow_the_sex() {
    let mut r = Registry::default();
    let mut s = source(Ident::form(WEAPON));
    s.poll = true;
    s.condition = 3;
    reg(
        &mut r,
        &s,
        &["w\\_male\\idle.kf", "w\\_male\\female\\idle.kf"],
    );
    assert!(r.has_polled_sets());
    let male = r.form_paths(WEAPON, false, &mut |c| c != FolderCondition::Female);
    assert_eq!(male, [b"w\\_male\\idle.kf".to_vec()]);
}
