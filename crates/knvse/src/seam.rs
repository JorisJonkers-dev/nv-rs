// SPDX-License-Identifier: GPL-3.0-only
//! The handlers at kNVSE's seams in the animation code.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `actor_overrides.cpp`
//! (`Overrides::Find`, `FindForGroup`, `Judge`, `ChoosePath`, `Consume`, `GetPlayingIdleFileStem`,
//! `GetTripleBase`, `CreateSequence`, `Overrides::Poll`) and `anim_overrides.cpp`
//! (`GetIdentity`, `SavedAnims::MatchesFolderCondition`, `GetCondition`).
//!
//! kNVSE detours the game where it picks a group's sequence (`HandleAnimationChange` and the map
//! lookups); the port asks one seam of its own instead:
//!
//! - `Animation::StartGroup` (`004948c0`): asked with the animation, the group and the slot
//!   before the game's sequence map is, it answers the sequence of the override set `FindForGroup`
//!   resolves for that actor, person and group (one of its files: the random or ordered variant
//!   that plays next), or nothing (the game's own path). The sequence is made from the file's
//!   `KFModel` as `Animation::AddAnimation` (`00490500`) makes one: a `BSAnimGroupSequence` of the
//!   model's group and sequence, added to the animation's controller manager. A sequence belongs
//!   to one manager, so it is made once per animation and model and kept ([`crate::State::cache`]).
//! - The animation's controller manager made (`0048ffd0`) and the animation torn down
//!   (`0048fb50`): what was kept for that animation is forgotten (`Overrides::OnAnimDataDelete`).
//! - Every frame ([`poll`]): a group started while a set with `pollCondition` was among its
//!   candidates is resolved again; when the set it resolves to changed, the group is started
//!   again in its slot (`Overrides::Poll`; kNVSE runs it after `Actor::PickAnimations`, the port
//!   on xNVSE's `MainGameLoop`).

use crate::registry::{FolderCondition, Identity, SetId};
use crate::{names, AnimState, Cached, State, Watch};
use engine_core::extend::{Owner, SiteSlot};
use engine_core::prelude::*;
use nvse::plugins::{msg, Message};

/// The seam in `Animation::StartGroup`.
pub const START_GROUP: SiteSlot = SiteSlot::new(Owner::Knvse, 0x0049_48c0);
/// The seam after the animation's controller manager is made (`0048ffd0`).
pub const MANAGER_MADE: SiteSlot = SiteSlot::new(Owner::Knvse, 0x0048_ffd0);
/// The seam after the animation let its controller manager go (`~Animation`, `0048fb50`).
pub const TORN_DOWN: SiteSlot = SiteSlot::new(Owner::Knvse, 0x0048_fb50);

/// `PlayerCharacter *g_thePlayer`.
pub(crate) const PLAYER_SINGLETON: u32 = 0x011d_ea3c;
/// `PlayerCharacter::GetAnimation(firstPerson)`.
pub(crate) const PLAYER_GET_ANIMATION: u32 = 0x0095_0a60;
/// `Animation +0x4`: the actor it animates.
pub(crate) const ANIMATION_ACTOR: u32 = 0x4;
/// `Animation +0xd8`: `NiPointer<NiControllerManager>`.
pub(crate) const ANIMATION_MANAGER: u32 = 0xd8;
/// `Animation +0xdc`: its map of groups (`mapAnimSequenceBase`).
pub(crate) const ANIMATION_MAP: u32 = 0xdc;
/// `TESForm +0x4` (type) and `+0xC` (form id).
pub(crate) const FORM_TYPE: u32 = 0x4;
pub(crate) const FORM_ID: u32 = 0xc;
/// `Animation +0x4c`: the group playing in each of the 8 slots (`u16[8]`).
const ANIMATION_GROUPS: u32 = 0x4c;
const SLOTS: u32 = 8;
/// `Animation::StartGroup(group, slot)`, the function the seam is in.
const ANIMATION_START_GROUP: u32 = 0x0049_48c0;

/// `KFModel` getters: its sequence (+4) and its animation group (+8).
pub(crate) const KF_MODEL_SEQUENCE: u32 = 0x007f_a950;
pub(crate) const KF_MODEL_ANIM_GROUP: u32 = 0x0055_85e0;
/// `NiNew` of a block (`00aa13e0`), and the size of a `BSAnimGroupSequence`.
pub(crate) const NI_OPERATOR_NEW: u32 = 0x00aa_13e0;
const ANIM_GROUP_SEQUENCE_SIZE: u32 = 0x78;
/// `BSAnimGroupSequence::BSAnimGroupSequence(group, sequence)`.
pub(crate) const ANIM_GROUP_SEQUENCE_CONSTRUCT: u32 = 0x004e_e9f0;
/// `NiControllerManager::AddSequence(sequence, name, storeTargets)` and the name
/// `AddAnimation` passes.
pub(crate) const MANAGER_ADD_SEQUENCE: u32 = 0x00a2_f0c0;
pub(crate) const ACCUM_ROOT_NAME: u32 = 0x011f_49e0;

/// `NiTPointerMap<AnimSequenceBase*>::Lookup` (`0049c390`, thiscall: map, key, out).
pub(crate) const MAP_LOOKUP: u32 = 0x0049_c390;
/// `AnimSequenceBase::GetSequenceByIndex` (virtual, `+0x10`).
pub(crate) const GET_SEQUENCE_BY_INDEX: u32 = 0x10;
/// `NiControllerSequence +0x8`: its name.
pub(crate) const SEQUENCE_NAME: u32 = 0x8;
/// `NiControllerSequence +0x40`: the manager that owns it.
const SEQUENCE_OWNER: u32 = 0x40;

/// The game's random number (`GetRandomUInt`: `00aa5230` on the generator at `011c4180`).
const RANDOM_UINT: u32 = 0x00aa_5230;
const RANDOM_GENERATOR: u32 = 0x011c_4180;

/// `Actor`: `+0x20` its base form, `+0x44` its extra data, `+0x68` its process.
const REF_BASE_FORM: u32 = 0x20;
const REF_EXTRA: u32 = 0x44;
const ACTOR_PROCESS: u32 = 0x68;
/// `BaseProcess::GetWeaponInfo` (virtual, `+0x148`): the held weapon's inventory entry, whose
/// `+0x0` is its extra data lists and `+0x8` its form.
const GET_WEAPON_INFO: u32 = 0x148;
/// `BaseExtraList::GetByType` (`00410220`, thiscall).
const EXTRA_GET_BY_TYPE: u32 = 0x0041_0220;
/// `kExtraData_WeaponModFlags` (its flags byte at `+0xC`) and `kExtraData_LeveledCreature` (its
/// actor base at `+0x10`).
const EXTRA_WEAPON_MOD_FLAGS: u32 = 0x8d;
const EXTRA_LEVELED_CREATURE: u32 = 0x2e;
/// `kFormType_TESNPC`; an NPC's base data flags (`+0x34`, bit 0 female) and race (`+0x110`).
pub(crate) const FORM_TYPE_NPC: u8 = 0x2a;
const NPC_FLAGS: u32 = 0x34;
const NPC_RACE: u32 = 0x110;
/// `Actor::HasCrippledLegs` (`008b7b70`).
const HAS_CRIPPLED_LEGS: u32 = 0x008b_7b70;

/// The `StartGroup` seam's handler: words `[animation, group, slot]`. `None` while no set is
/// registered, for an animation of no actor or without a controller manager, and when no set
/// answers or its file gives no sequence. A group with a polled candidate is watched while it
/// plays ([`poll`]).
pub fn start_group(e: &mut Engine, words: &[u32]) -> Option<u32> {
    let (animation, group, slot) = (words[0], words[1] as u16, words[2]);
    // `HandleAnimationChange`: a sequence `QueueNextAnim` queued for the group plays first (not
    // polled: a script chose it).
    if let Some(queued) = crate::play::take_queued(e, animation, group) {
        crate::extra::handle(e, animation, queued, crate::extra::Player::Group);
        return Some(queued);
    }
    if e.ext_free::<crate::Active>().count() == 0 {
        return None;
    }
    let actor = e.mem.u32(animation + ANIMATION_ACTOR);
    if actor == 0 {
        return None;
    }
    let first_person = is_first_person(e, actor, animation);
    let identity = identity(e, actor);
    let (set, polled) = find_for_group(e, animation, actor, &identity, first_person, group);
    if polled {
        let count = {
            let watched = &mut e.ext::<State>().watched;
            watched.insert((animation, group), Watch { slot, set });
            watched.len()
        };
        crate::set_watched(e, count);
    }
    let set = set?;
    play(e, animation, actor, set, group)
}

/// Whether `animation` is the player's first-person one.
fn is_first_person(e: &mut Engine, actor: u32, animation: u32) -> bool {
    let player: u32 = e.global(PLAYER_SINGLETON);
    player != 0
        && actor == player
        && e.call(PLAYER_GET_ANIMATION, &args![player, 1u32]).u32() == animation
}

fn form_id(e: &Engine, form: u32) -> u32 {
    if form == 0 {
        0
    } else {
        e.mem.u32(form + FORM_ID)
    }
}

/// The held weapon's inventory entry (`BaseProcess::GetWeaponInfo`), 0 for none.
pub(crate) fn weapon_info(e: &mut Engine, actor: u32) -> u32 {
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    if process == 0 {
        return 0;
    }
    e.vcall(process, GET_WEAPON_INFO, &args![]).u32()
}

/// `Overrides::GetIdentity`: the actor's, its weapon's, base form's, race's and actor base's ids.
pub fn identity(e: &mut Engine, actor: u32) -> Identity {
    let mut id = Identity {
        actor: form_id(e, actor),
        ..Identity::default()
    };
    let info = weapon_info(e, actor);
    if info != 0 {
        id.weapon = form_id(e, e.mem.u32(info + 8));
    }
    let base = e.mem.u32(actor + REF_BASE_FORM);
    if base != 0 {
        id.base_form = form_id(e, base);
        if e.mem.u8(base + FORM_TYPE) == FORM_TYPE_NPC {
            id.race = form_id(e, e.mem.u32(base + NPC_RACE));
        }
        // `Actor::GetActorBase`: a base made at run time is its leveled creature's actor base.
        let mut actor_base = base;
        if id.base_form >> 24 == 0xff {
            let extra = e
                .call(
                    EXTRA_GET_BY_TYPE,
                    &args![actor + REF_EXTRA, EXTRA_LEVELED_CREATURE],
                )
                .u32();
            if extra != 0 {
                actor_base = e.mem.u32(extra + 0x10);
            }
        }
        id.actor_base = form_id(e, actor_base);
    }
    id
}

/// `SavedAnims::MatchesFolderCondition`.
pub fn matches_folder(e: &mut Engine, actor: u32, folder: FolderCondition) -> bool {
    let base = e.mem.u32(actor + REF_BASE_FORM);
    let is_npc = base != 0 && e.mem.u8(base + FORM_TYPE) == FORM_TYPE_NPC;
    let female = is_npc && e.mem.u8(base + NPC_FLAGS) & 1 != 0;
    let weapon_mod = |e: &mut Engine, flag: u8| {
        let info = weapon_info(e, actor);
        if info == 0 || e.mem.u32(info + 8) == 0 {
            return false;
        }
        let lists = e.mem.u32(info);
        let xdata = if lists == 0 { 0 } else { e.mem.u32(lists) };
        if xdata == 0 {
            return false;
        }
        let flags = e
            .call(EXTRA_GET_BY_TYPE, &args![xdata, EXTRA_WEAPON_MOD_FLAGS])
            .u32();
        flags != 0 && e.mem.u8(flags + 0xc) & flag != 0
    };
    match folder {
        FolderCondition::None => true,
        FolderCondition::Male => !female,
        FolderCondition::Female => female,
        FolderCondition::Mod1 => weapon_mod(e, 1),
        FolderCondition::Mod2 => weapon_mod(e, 2),
        FolderCondition::Mod3 => weapon_mod(e, 4),
        FolderCondition::Hurt => e.call(HAS_CRIPPLED_LEGS, &args![actor]).bool(),
        FolderCondition::Human => {
            let player: u32 = e.global(PLAYER_SINGLETON);
            actor == player || is_npc
        }
    }
}

/// `GetPlayingIdleFileStem`: for the dynamic and special idle groups, the stem of the idle's
/// file the animation's map holds for the group (lower case).
fn playing_idle_stem(e: &mut Engine, animation: u32, group: u16) -> Option<Vec<u8>> {
    if group != names::group::DYNAMIC_IDLE && group != names::group::SPECIAL_IDLE {
        return None;
    }
    let map = e.mem.u32(animation + ANIMATION_MAP);
    if map == 0 {
        return None;
    }
    let base = e.with_stack(4, |e, out| {
        e.mem.set_u32(out.addr(), 0);
        e.call(MAP_LOOKUP, &args![map, u32::from(group), out.addr()]);
        e.mem.u32(out.addr())
    });
    if base == 0 {
        return None;
    }
    let sequence = e.vcall(base, GET_SEQUENCE_BY_INDEX, &args![-1i32]).u32();
    if sequence == 0 {
        return None;
    }
    let name_at = e.mem.u32(sequence + SEQUENCE_NAME);
    if name_at == 0 {
        return Some(Vec::new());
    }
    let name = e.mem.cstr(name_at).to_vec();
    Some(names::stem(&name).to_ascii_lowercase())
}

/// The set's condition script, compiled from its text on first use (`GetCondition`); 0 when it
/// has none or its text does not compile (then never again).
fn condition_of(e: &mut Engine, set: SetId) -> u32 {
    let (script, text, failed) = {
        let s = e.ext::<State>().registry.set(set);
        (s.condition, s.condition_text.clone(), s.condition_failed)
    };
    if script != 0 || text.is_empty() || failed {
        return script;
    }
    let script = compile_condition(e, &text);
    let registry = &mut e.ext::<State>().registry;
    if script == 0 {
        registry.set_mut(set).condition_failed = true;
        registry.report(crate::registry::ProblemKind::Condition, &text);
    } else {
        registry.set_mut(set).condition = script;
    }
    script
}

/// Whether the set can play for the actor's group now (`Judge` == `Plays`): enabled, its folder
/// condition met, a file that is not a start or stop transition, a file of the special idle
/// playing, and its condition true.
fn judge(e: &mut Engine, set: SetId, actor: u32, idle: &Option<Vec<u8>>) -> bool {
    let (enabled, folder, transitions, has_plain, has_idle, conditional, empty) = {
        let s = e.ext::<State>().registry.set(set);
        (
            s.is_enabled(),
            s.folder,
            s.has_transitions,
            s.anims.iter().any(|a| !a.start && !a.stop),
            idle.as_ref().is_none_or(|stem| {
                s.anims
                    .iter()
                    .any(|a| names::stem(&a.path).eq_ignore_ascii_case(stem))
            }),
            s.has_condition(),
            s.anims.is_empty(),
        )
    };
    if !enabled || !matches_folder(e, actor, folder) {
        return false;
    }
    if transitions && !has_plain {
        return false;
    }
    if !has_idle {
        return false;
    }
    if conditional {
        let script = condition_of(e, set);
        if script == 0 || !condition_holds(e, script, actor) {
            return false;
        }
    }
    !empty
}

/// `Overrides::Find`: the first candidate set that plays, and whether a candidate polls.
fn find(
    e: &mut Engine,
    animation: u32,
    actor: u32,
    identity: &Identity,
    first_person: bool,
    group: u16,
) -> (Option<SetId>, bool) {
    let candidates = {
        let registry = &e.ext::<State>().registry;
        if !registry.has_group(first_person, group) {
            return (None, false);
        }
        registry.candidates(identity, first_person, group)
    };
    let polled = candidates
        .iter()
        .any(|&id| e.ext::<State>().registry.set(id).poll);
    let idle = playing_idle_stem(e, animation, group);
    for id in candidates {
        if judge(e, id, actor, &idle) {
            return (Some(id), polled);
        }
    }
    (None, polled)
}

/// `Overrides::Find(group, animation)` for a script command: the files of the first candidate set
/// of the animation's actor that plays for the group, none when the animation has no actor or the
/// actor no process, or no set plays. Every file counts (`IsFileEnabled`: the port has no menu
/// where a user turns a file off).
pub(crate) fn override_files(e: &mut Engine, animation: u32, group: u16) -> Option<Vec<Vec<u8>>> {
    let actor = e.mem.u32(animation + ANIMATION_ACTOR);
    if actor == 0 || e.mem.u32(actor + ACTOR_PROCESS) == 0 {
        return None;
    }
    let first_person = is_first_person(e, actor, animation);
    let identity = identity(e, actor);
    let set = find(e, animation, actor, &identity, first_person, group).0?;
    let s = e.ext::<State>().registry.set(set);
    Some(s.anims.iter().map(|a| a.path.clone()).collect())
}

/// `Overrides::FindForGroup`: a set of the base group that matches every variant of it
/// (`matchBaseGroupId`), else `Find`'s for the full group.
fn find_for_group(
    e: &mut Engine,
    animation: u32,
    actor: u32,
    identity: &Identity,
    first_person: bool,
    group: u16,
) -> (Option<SetId>, bool) {
    let (base, base_polled) = find(e, animation, actor, identity, first_person, group & 0xff);
    if let Some(set) = base {
        if e.ext::<State>().registry.set(set).match_base {
            return (Some(set), base_polled);
        }
    }
    // The full group is the base group: asking again would answer the same.
    if group == group & 0xff {
        return (base, base_polled);
    }
    let (set, polled) = find(e, animation, actor, identity, first_person, group);
    (set, polled || (base.is_some() && base_polled))
}

/// `GetTripleBase`: the first group of the aim, attack or throw triple the group is in.
fn triple_base(group: u16) -> Option<u16> {
    use names::group as g;
    let base = group & 0xff;
    if (g::AIM..=g::AIM_IS_DOWN).contains(&base) {
        Some(g::AIM)
    } else if (g::ATTACK_LEFT..=g::ATTACK_SPIN2_IS_DOWN).contains(&base) {
        Some(g::ATTACK_LEFT)
    } else if (g::PLACE_MINE..=g::ATTACK_THROW8_IS_DOWN).contains(&base) {
        Some(g::PLACE_MINE)
    } else {
        None
    }
}

/// The game's random number below `n`.
fn random(e: &mut Engine, n: u32) -> u32 {
    e.call(RANDOM_UINT, &args![RANDOM_GENERATOR, n]).u32()
}

/// `ChoosePath` and `Consume`: the index of the set's file that plays next for the group, or none.
/// The filter (`PathFilter`): no start or stop file, the special idle's file when one plays, no
/// file that failed to load for this animation. A reload's partial and ammo-swap files are left
/// for the plain reload: the port does not yet track which kind of reload the actor makes
/// (kNVSE's `ReloadKinds`), so the conservative choice is the plain one.
fn choose(e: &mut Engine, animation: u32, set: SetId, group: u16) -> Option<usize> {
    let idle = playing_idle_stem(e, animation, group);
    let (paths, has_order, has_transitions, reload_kinds): (Vec<_>, _, _, _) = {
        let s = e.ext::<State>().registry.set(set);
        (
            s.anims.clone(),
            s.has_order,
            s.has_transitions,
            s.has_partial_reload || s.has_ammo_swap,
        )
    };
    let is_reload = reload_kinds
        && (names::group::RELOAD_W_START..=names::group::RELOAD_Z).contains(&(group & 0xff));
    let failed = |e: &mut Engine, p: &[u8]| {
        e.ext::<State>()
            .anims
            .get(&animation)
            .is_some_and(|a| a.failed.contains(p))
    };
    if paths.len() == 1 && idle.is_none() && !has_transitions {
        return (!failed(e, &paths[0].path)).then_some(0);
    }
    let mut ok = Vec::new();
    for (i, a) in paths.iter().enumerate() {
        if a.start || a.stop {
            continue;
        }
        if let Some(stem) = &idle {
            if !names::stem(&a.path).eq_ignore_ascii_case(stem) {
                continue;
            }
        }
        if is_reload && (a.partial_reload || a.ammo_swap) {
            continue;
        }
        if failed(e, &a.path) {
            continue;
        }
        ok.push(i);
    }
    let count = ok.len() as u32;
    if count == 0 {
        return None;
    }
    if count == 1 {
        return Some(ok[0]);
    }
    let triple = if has_order { None } else { triple_base(group) };
    let state: &mut AnimState = e.ext::<State>().anims.entry(animation).or_default();
    // The up and down groups follow the variant their aim (attack) group played.
    if let Some(base) = triple {
        if ((group & 0xff) - base) % 3 != 0 && state.triple_index < count {
            return Some(ok[state.triple_index as usize]);
        }
    }
    let variant = state.variants.entry(set).or_default();
    let index = match variant.next {
        Some(i) if i < count => i,
        _ => {
            let played = variant.played;
            let i = if has_order {
                played % count
            } else {
                random(e, count)
            };
            let variant = e
                .ext::<State>()
                .anims
                .entry(animation)
                .or_default()
                .variants
                .entry(set)
                .or_default();
            variant.next = Some(i);
            i
        }
    };
    // Consumed: the next play chooses again.
    let state = e.ext::<State>().anims.entry(animation).or_default();
    if let Some(base) = triple_base(group) {
        if ((group & 0xff) - base) % 3 == 0 {
            state.triple_index = index;
        }
    }
    let variant = state.variants.entry(set).or_default();
    variant.next = None;
    variant.played = variant.played.wrapping_add(1);
    Some(ok[index as usize])
}

/// The set's chosen file as a sequence of `animation`, or none (the game's own path plays).
fn play(e: &mut Engine, animation: u32, _actor: u32, set: SetId, group: u16) -> Option<u32> {
    let index = choose(e, animation, set, group)?;
    let path = e.ext::<State>().registry.set(set).anims[index].path.clone();
    let kf = crate::model(e, &path);
    if kf == 0 {
        e.ext::<State>()
            .anims
            .entry(animation)
            .or_default()
            .failed
            .insert(path);
        return None;
    }
    let sequence = sequence_for(e, animation, kf)?;
    // `Overrides::Play`: the play is tracked for what it does while it lasts.
    crate::extra::handle(e, animation, sequence, crate::extra::Player::Group);
    Some(sequence)
}

/// Each watched group, once a frame: dropped when it no longer plays in any slot or has no
/// polled candidate, else started again in its slot when the set it resolves to changed.
pub fn poll(e: &mut Engine) {
    if e.ext_free::<crate::Active>().watched() == 0 {
        return;
    }
    let watched: Vec<((u32, u16), Watch)> = e
        .ext::<State>()
        .watched
        .iter()
        .map(|(&k, &v)| (k, v))
        .collect();
    let mut gone = Vec::new();
    for ((animation, group), watch) in watched {
        let playing = (0..SLOTS).any(|i| e.mem.u16(animation + ANIMATION_GROUPS + 2 * i) == group);
        let actor = e.mem.u32(animation + ANIMATION_ACTOR);
        if !playing || actor == 0 {
            gone.push((animation, group));
            continue;
        }
        let (now, polled) = if e.ext_free::<crate::Active>().count() == 0 {
            (None, false)
        } else {
            let first_person = is_first_person(e, actor, animation);
            let identity = identity(e, actor);
            find_for_group(e, animation, actor, &identity, first_person, group)
        };
        if !polled {
            gone.push((animation, group));
        }
        if now != watch.set {
            e.ext::<State>()
                .watched
                .insert((animation, group), Watch { set: now, ..watch });
            e.call(
                ANIMATION_START_GROUP,
                &args![animation, u32::from(group), watch.slot],
            );
        }
    }
    unwatch(e, |k| gone.contains(k));
}

/// Stops watching the groups `which` picks.
fn unwatch(e: &mut Engine, which: impl Fn(&(u32, u16)) -> bool) {
    let count = {
        let watched = &mut e.ext::<State>().watched;
        watched.retain(|k, _| !which(k));
        watched.len()
    };
    crate::set_watched(e, count);
}

/// The plugin's listener: the override folders read at the deferred start (kNVSE's
/// `FileAnimations::StartLoading` at `kMessage_DeferredInit`), [`poll`] every frame; a load or
/// the main menu ends every watch.
pub fn listen(e: &mut Engine, m: &Message) {
    match m.kind {
        msg::DEFERRED_INIT => crate::files::load(e),
        msg::MAIN_GAME_LOOP => {
            poll(e);
            crate::extra::update(e);
            crate::queue::run_queued(e);
        }
        msg::PRE_LOAD_GAME | msg::EXIT_TO_MAIN_MENU
            if e.ext_free::<crate::Active>().watched() != 0 =>
        {
            unwatch(e, |_| true);
        }
        _ => {}
    }
}

/// The sequence made from `kf` for `animation`: the one kept while the animation still has the
/// manager it was added to, else a new one (the stale one forgotten first). kNVSE's
/// `CreateSequence` takes the model's own sequence while nothing else refers to it; the port
/// always makes the animation its own (`AddAnimation`'s way), which plays the same keys.
fn sequence_for(e: &mut Engine, animation: u32, kf: u32) -> Option<u32> {
    let manager = e.mem.u32(animation + ANIMATION_MANAGER);
    if manager == 0 {
        return None;
    }
    let kept = e.ext::<State>().cache.get(&(animation, kf)).copied();
    if let Some(c) = kept {
        if c.manager == manager {
            // A sequence this manager refused is not made again (sequence 0).
            if c.sequence == 0 {
                return None;
            }
            // `Overrides::Load`: the engine takes an idle's sequence out of the manager when the
            // idle ends (`Animation::AnimIdleFree`); one without an owner is added back, with no
            // name, or not answered.
            if e.mem.u32(c.sequence + SEQUENCE_OWNER) == 0 {
                let added = e.with_stack(4, |e, name| {
                    e.mem.set_u32(name.addr(), 0);
                    e.call(
                        MANAGER_ADD_SEQUENCE,
                        &args![manager, c.sequence, name.addr(), 1u32],
                    )
                    .bool()
                });
                if !added {
                    return None;
                }
            }
            return Some(c.sequence);
        }
        forget(e, |&(a, k)| a == animation && k == kf);
    }
    let source = e.call(KF_MODEL_SEQUENCE, &args![kf]).u32();
    let group = e.call(KF_MODEL_ANIM_GROUP, &args![kf]).u32();
    if source == 0 || group == 0 {
        return None;
    }
    let block = e
        .call(NI_OPERATOR_NEW, &args![ANIM_GROUP_SEQUENCE_SIZE])
        .u32();
    if block == 0 {
        return None;
    }
    let sequence = e
        .call(ANIM_GROUP_SEQUENCE_CONSTRUCT, &args![block, group, source])
        .u32();
    let added = e
        .call(
            MANAGER_ADD_SEQUENCE,
            &args![manager, sequence, ACCUM_ROOT_NAME, 1u32],
        )
        .bool();
    let sequence = if added { sequence } else { 0 };
    e.call(crate::KF_MODEL_ADD_REF, &args![kf]);
    let count = {
        let cache = &mut e.ext::<State>().cache;
        cache.insert((animation, kf), Cached { manager, sequence });
        cache.len()
    };
    crate::set_cached(e, count);
    (sequence != 0).then_some(sequence)
}

/// `Overrides::Load(path, animData)`: the animation's sequence of the KF at `path` (lower case),
/// made and added to its manager the first time; none for a file that failed before for this
/// animation, or that does not load (then remembered as failed).
pub(crate) fn load(e: &mut Engine, animation: u32, path: &[u8]) -> Option<u32> {
    let failed = e
        .ext::<State>()
        .anims
        .get(&animation)
        .is_some_and(|a| a.failed.contains(path));
    if failed {
        return None;
    }
    let kf = crate::model(e, path);
    if kf == 0 {
        e.ext::<State>()
            .anims
            .entry(animation)
            .or_default()
            .failed
            .insert(path.to_vec());
        return None;
    }
    sequence_for(e, animation, kf)
}

/// The handler of the manager-made and torn-down seams: words `[animation]`. Forgets what was
/// kept for that animation (`Overrides::OnAnimDataDelete`); answers nothing.
pub fn forget_animation(e: &mut Engine, words: &[u32]) -> Option<u32> {
    let animation = words[0];
    if e.ext_free::<crate::Active>().watched() != 0 {
        unwatch(e, |&(a, _)| a == animation);
    }
    let had_queued = e
        .ext::<State>()
        .anims
        .remove(&animation)
        .is_some_and(|a| !a.queued.is_empty());
    if had_queued {
        crate::sync_queued(e);
    }
    crate::switch::forget_animation(e, animation);
    crate::extra::forget_animation(e, animation);
    if e.ext_free::<crate::Active>().cached() == 0 {
        return None;
    }
    forget(e, |&(a, _)| a == animation);
    None
}

/// Forgets the kept sequences whose (animation, model) `which` picks and gives their models'
/// references back. The sequences themselves are their managers'.
pub(crate) fn forget(e: &mut Engine, which: impl Fn(&(u32, u32)) -> bool) {
    let (gone, count) = {
        let cache = &mut e.ext::<State>().cache;
        let gone: Vec<(u32, u32)> = cache.keys().filter(|k| which(k)).copied().collect();
        for k in &gone {
            cache.remove(k);
        }
        (gone, cache.len())
    };
    crate::set_cached(e, count);
    for (_, kf) in gone {
        e.call(crate::KF_MODEL_RELEASE, &args![kf]);
    }
}

/// The condition compiled from a text: xNVSE's `CompileExpression`, the source kNVSE's
/// `CompileConditionScript` builds (`SetFunctionValue (<text>)` in a function block, or the text
/// itself when it names `SetFunctionValue`).
#[cfg(not(test))]
fn compile_condition(e: &mut Engine, text: &[u8]) -> u32 {
    nvse::compile_script::compile_expression(e, text)
}

// The unit tests answer compiles from a table: (text, script).
#[cfg(test)]
thread_local! {
    pub(crate) static COMPILED: std::cell::RefCell<Vec<(Vec<u8>, u32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn compile_condition(_: &mut Engine, text: &[u8]) -> u32 {
    COMPILED.with(|c| {
        c.borrow()
            .iter()
            .find(|(t, _)| t == text)
            .map_or(0, |(_, s)| *s)
    })
}

/// Whether the condition function returns true with the actor as its calling reference (xNVSE's
/// function call; kNVSE reads the result's number, so a result that is no number is false).
#[cfg(not(test))]
fn condition_holds(e: &mut Engine, script: u32, actor: u32) -> bool {
    use nvse::expr::Tok;
    match nvse::functions::call(
        e,
        nvse::functions::Caller::internal(script, actor, 0, vec![]),
    ) {
        Some(Tok::Number { v, .. }) => v != 0.0,
        Some(Tok::Bool(b)) => b,
        _ => false,
    }
}

// The unit tests answer conditions from a table (no script runs in them): (script, actor) asked,
// and the scripts that hold.
#[cfg(test)]
pub(crate) type Conditions = (Vec<(u32, u32)>, Vec<u32>);

#[cfg(test)]
thread_local! {
    pub(crate) static CONDITIONS: std::cell::RefCell<Conditions> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

#[cfg(test)]
fn condition_holds(_: &mut Engine, script: u32, actor: u32) -> bool {
    CONDITIONS.with(|c| {
        let mut c = c.borrow_mut();
        c.0.push((script, actor));
        c.1.contains(&script)
    })
}

#[cfg(test)]
#[path = "seam_tests.rs"]
mod tests;
