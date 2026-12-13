// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE built in (ADR-0016, "later built-ins"; nv-rs#865, #160, #550): the plugin's behaviour
//! translated into the port's Rust from its source, korri123/kNVSE at 0777ffb (version 40), by
//! korri123 (Kormakur) and its contributors. See `NOTICE` for what was taken and the credit.
//!
//! What is here:
//! - [`registry`]: the override sets, per point of view, identifier (a form, a mod or every
//!   actor) and animation group (`anim_overrides.cpp`);
//! - [`files`]: the `Data\Meshes\AnimGroupOverride` folders and JSON files read at the deferred
//!   start (`file_animations.cpp`);
//! - [`seam`]: the handler at the seam in `Animation::StartGroup` (`004948c0`) that plays the set
//!   the actor's candidates resolve to (`actor_overrides.cpp`), and the polling of conditions;
//! - [`commands`]: the script commands; [`playing`]: those that read and set the animations an
//!   actor plays;
//! - [`names`]: what a file's name says;
//! - [`identity`]: the plugin as xNVSE's plugin list holds it.
//!
//! The plugin answers "installed" only when the host's row `NV_KNVSE_INSTALLED` asks for it
//! ([`set_answers_installed`]; off in every preset until its commands are checked in the game,
//! nv-rs#1329, nv-rs#1336). Off, [`install`] registers nothing, so the game runs as it did without
//! this crate, and the host's plugin loader treats a player's `kNVSE.dll` as a plugin with no
//! built-in counterpart ([`answers_installed`]).

pub mod actions;
pub mod additive;
pub mod attributes;
pub mod commands;
pub mod extra;
pub mod files;
pub mod identity;
pub mod loading;
pub mod names;
pub mod play;
pub mod playing;
pub mod priorities;
pub mod queue;
pub mod registry;
pub mod seam;
pub mod sequence_names;
pub mod sequences;
pub mod settings;
pub mod switch;
pub mod text_keys;

use engine_core::prelude::*;
use registry::SetId;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU32, Ordering};

/// Whether kNVSE answers "installed" when the host gives no switch ([`set_answers_installed`]): off.
/// The host's row `NV_KNVSE_INSTALLED` (`bKNVSEInstalled` in Fallout.ini's `[nv-rs Fixes]`, off in
/// every preset until the commands are checked in the game) is what turns it on for a run.
pub const ANSWERS_INSTALLED: bool = false;

/// `KFModel` release of one manual reference (`0043bac0`, as `~Animation` runs it on its models).
pub(crate) const KF_MODEL_RELEASE: u32 = 0x0043_bac0;
/// `KFModel` add of one manual reference (`0043be10`, as `ModelLoader::LoadKF` takes it).
pub(crate) const KF_MODEL_ADD_REF: u32 = 0x0043_be10;
/// The `ModelLoader` singleton pointer and `ModelLoader::LoadKF(name)` (one manual reference on
/// the model it answers).
pub(crate) const MODEL_LOADER: u32 = 0x011c_3b3c;
pub(crate) const MODEL_LOADER_LOAD_KF: u32 = 0x0044_71c0;
/// The longest path handed to the loader (the game's path buffers hold 0x104 bytes).
pub(crate) const MAX_PATH: usize = 0x103;

/// A sequence the seam made for one animation from one model (`seam`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cached {
    /// The animation's controller manager the sequence was added to.
    pub manager: u32,
    /// The `BSAnimGroupSequence`; 0 when the manager refused it (not made again for that manager).
    pub sequence: u32,
}

/// The variant of a multi-file set that plays next for an animation (`ActorOverrides::Variant`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Variant {
    /// Index among the files that can play, chosen and not yet played.
    pub next: Option<u32>,
    /// How often the set played (an ordered set's turn).
    pub played: u32,
}

/// Per animation (`ActorOverrides`): the variants, the aim triple's index, the files that failed
/// to load.
#[derive(Debug, Clone, Default)]
pub struct AnimState {
    pub variants: BTreeMap<SetId, Variant>,
    pub triple_index: u32,
    pub failed: BTreeSet<Vec<u8>>,
    /// The sequences `QueueNextAnim` queued, with their full group, oldest first: each plays in
    /// place of its group's next start (`ActorOverrides::queued`).
    pub queued: Vec<(u16, u32)>,
}

/// A group watched for its polled conditions: the slot word its start was given and the set it
/// resolved to then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    pub slot: u32,
    pub set: Option<SetId>,
}

/// kNVSE built in on this engine: its state, one slot per engine ([`Engine::ext`]), shared by the
/// real threads' engines once installed.
#[derive(Default)]
pub struct State {
    /// [`install`] ran.
    pub installed: bool,
    /// The switch of [`set_answers_installed`], when it was given.
    pub answers: Option<bool>,
    /// [`install`] registered the commands and seams: kNVSE answers "installed" in this run.
    pub answering: bool,
    /// The override sets.
    pub registry: registry::Registry,
    /// The models loaded by path, each with one manual reference (0: it did not load).
    pub models: BTreeMap<Vec<u8>, u32>,
    /// The sequences the seam made, by (animation, model). Each holds a manual reference on its
    /// model; the controller manager holds the sequence.
    pub cache: BTreeMap<(u32, u32), Cached>,
    /// Per animation.
    pub anims: BTreeMap<u32, AnimState>,
    /// The (animation, group) pairs started with a polled set among their candidates.
    pub watched: BTreeMap<(u32, u16), Watch>,
    /// The override folders were read.
    pub files_loaded: bool,
    /// The exe's group names, move type and hand type names, read once (`names`).
    pub group_names: Option<files::GroupNames>,
    /// The condition scripts whose variables were saved, once per registration that gave one.
    pub saved: Vec<u32>,
    /// kNVSE's settings (`kNVSE.ini`; `settings.rs`).
    pub settings: settings::Values,
    /// `kNVSE.ini` was read (at the first use of a setting).
    pub settings_loaded: bool,
    /// The script operations waiting for the main thread (`g_mainThreadQueue`; `queue`).
    pub queue: Vec<queue::Op>,
    /// The switch each animated node's Animation is making (`kAnimationExtraData::openSwitch`).
    pub switches: BTreeMap<u32, switch::Open>,
    /// What kNVSE keeps per sequence of a manager, by (manager, sequence)
    /// (`SequenceExtraData`): its ease and its additive data.
    pub sequences: BTreeMap<(u32, u32), switch::SequenceData>,
    /// The manager each Animation had when kNVSE kept data for its sequences, so that the data
    /// goes with the Animation.
    pub managers: BTreeMap<u32, u32>,
    /// The additive interpolators of a node, by (node, interpolator)
    /// (`kBlendInterpolatorExtraData`'s items; `additive`).
    pub interps: BTreeMap<(u32, u32), additive::Interp>,
    /// The plays kNVSE tracks, by sequence (`g_timeTrackedAnims`; `extra`).
    pub times: BTreeMap<u32, extra::AnimTime>,
    /// The scripts of each custom animation group, by its lower-case name (`g_customAnimGroups`):
    /// (script, clean-up script or 0).
    pub custom_groups: BTreeMap<Vec<u8>, Vec<(u32, u32)>>,
    /// The name of the sequence whose scripts run now (`g_globals.thisAnimScriptPath`), empty
    /// outside them.
    pub this_anim: Vec<u8>,
}

/// The counts the seams read without the shared slot's lock ([`Engine::ext_free`]): the first
/// test on every group start and every manager rebuild.
#[derive(Default)]
pub struct Active {
    overrides: AtomicU32,
    cached: AtomicU32,
    watched: AtomicU32,
    queued: AtomicU32,
}

impl Active {
    /// The count of sets on the registry's stacks.
    pub fn count(&self) -> u32 {
        self.overrides.load(Ordering::Relaxed)
    }

    /// The count of sequences the seam keeps.
    pub fn cached(&self) -> u32 {
        self.cached.load(Ordering::Relaxed)
    }

    /// The count of groups watched every frame.
    pub fn watched(&self) -> u32 {
        self.watched.load(Ordering::Relaxed)
    }

    /// The count of sequences `QueueNextAnim` queued.
    pub fn queued(&self) -> u32 {
        self.queued.load(Ordering::Relaxed)
    }
}

/// Sets whether [`install`] builds the plugin on this engine (before [`install`]); without it
/// [`ANSWERS_INSTALLED`] decides.
pub fn set_answers_installed(e: &mut Engine, on: bool) {
    e.ext::<State>().answers = Some(on);
}

/// Builds the plugin into the engine, after JohnnyGuitar NVSE, when it answers "installed"
/// ([`set_answers_installed`], else [`ANSWERS_INSTALLED`]). Once per engine; a second call does
/// nothing.
pub fn install(e: &mut Engine) {
    let on = e.ext::<State>().answers.unwrap_or(ANSWERS_INSTALLED);
    install_as(e, on);
}

/// [`install`] with the flag given (the tests check both answers).
pub fn install_as(e: &mut Engine, answers_installed: bool) {
    if e.ext::<State>().installed {
        return;
    }
    e.ext::<State>().installed = true;
    e.ext::<State>().answering = answers_installed;
    // Made before the threads start, as a lock-free slot must be.
    e.ext_free::<Active>();
    if answers_installed {
        e.on_site(seam::START_GROUP, seam::start_group);
        e.on_site(seam::MANAGER_MADE, seam::forget_animation);
        e.on_site(seam::TORN_DOWN, seam::forget_animation);
        // Animation paths in one case (nv-rs#1365).
        e.on_site(
            sequence_names::SEQUENCE_NAMED,
            sequence_names::sequence_named,
        );
        e.on_site(
            sequence_names::SEQUENCE_BY_NAME,
            sequence_names::sequence_by_name,
        );
        e.on_site(sequence_names::NAME_SEARCHED, sequence_names::name_searched);
        commands::install(e);
        // `kNVSE.ini` as kNVSE reads it at its load.
        settings::load_at_install(e);
        nvse::plugins::register(e, identity::plugin());
        // The folders are read at the deferred start; polled conditions every frame.
        nvse::plugins::listen_per_frame(e);
    }
    // The game's state, not one engine's: real threads' engines share it.
    e.share_ext::<State>();
}

/// Whether kNVSE answers "installed" in this run: [`install`] ran with the switch on, so its
/// commands are in the script command table and its seams are in. False before [`install`].
pub fn answers_installed(e: &mut Engine) -> bool {
    e.ext::<State>().answering
}

/// `Overrides::Register` on the engine's registry: a path's group from its name, else from its
/// loaded file ([`files::group_of`]). The number of files applied.
pub fn register(
    e: &mut Engine,
    source: &registry::Source,
    files: &[registry::File],
    enable: bool,
) -> usize {
    // Resolved before the registry is borrowed: the group of a file may need its model loaded.
    let mut groups: BTreeMap<Vec<u8>, u16> = BTreeMap::new();
    for f in files {
        let path = names::lower(&f.path);
        if let std::collections::btree_map::Entry::Vacant(slot) = groups.entry(path) {
            let g = files::group_of(e, slot.key());
            slot.insert(g);
        }
    }
    if source.condition != 0 && enable {
        save_condition(e, source.condition);
        e.ext::<State>().saved.push(source.condition);
    }
    let applied = {
        let registry = &mut e.ext::<State>().registry;
        registry.register(source, files, enable, &mut |p| {
            groups.get(p).copied().unwrap_or(registry::INVALID_GROUP)
        })
    };
    sync_count(e);
    applied
}

/// The sets' count for the seams' first test.
pub(crate) fn sync_count(e: &mut Engine) {
    let count = e.ext::<State>().registry.len();
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    e.ext_free::<Active>()
        .overrides
        .store(count, Ordering::Relaxed);
}

/// The model of the `.kf` file at `path` (lower case), loaded once with `ModelLoader::LoadKF` and
/// kept with that manual reference (kNVSE's `KFLoader`); 0 when it does not load.
pub fn model(e: &mut Engine, path: &[u8]) -> u32 {
    if let Some(&kf) = e.ext::<State>().models.get(path) {
        return kf;
    }
    let kf = load_kf(e, path);
    e.ext::<State>().models.insert(path.to_vec(), kf);
    kf
}

/// `ModelLoader::LoadKF(path)`: the model with one manual reference, 0 for none or a path too long.
pub(crate) fn load_kf(e: &mut Engine, path: &[u8]) -> u32 {
    if path.is_empty() || path.len() > MAX_PATH || path.contains(&0) {
        return 0;
    }
    let loader: u32 = e.global(MODEL_LOADER);
    if loader == 0 {
        return 0;
    }
    let size = (path.len() as u32 + 4) & !3;
    e.with_stack(size, |e, name| {
        e.mem.write(name.addr(), path);
        e.mem.set_u8(name.addr() + path.len() as u32, 0);
        e.call(MODEL_LOADER_LOAD_KF, &args![loader, name]).u32()
    })
}

/// `ReloadOverrideFiles` (`kNVSEReset`): what every animation keeps forgotten, every set dropped
/// (conditions' saved variables given back), every model let go, and the folders read again.
pub fn reset(e: &mut Engine) {
    // Every tracked play dropped first (`~AnimTime` eases out the plays it owns; no clean-up
    // scripts run).
    extra::drop_all(e);
    seam::forget(e, |_| true);
    let saved = {
        let s = e.ext::<State>();
        s.anims.clear();
        s.watched.clear();
        s.registry.clear();
        std::mem::take(&mut s.saved)
    };
    set_watched(e, 0);
    sync_queued(e);
    for script in saved {
        unsave_condition(e, script);
    }
    let models = std::mem::take(&mut e.ext::<State>().models);
    for kf in models.into_values().filter(|&k| k != 0) {
        e.call(KF_MODEL_RELEASE, &args![kf]);
    }
    sync_count(e);
    e.ext::<State>().files_loaded = false;
    files::load(e);
}

/// The condition lambda's variables kept while the registry holds it (xNVSE's lambda rules,
/// kNVSE's `LambdaVariableContext`).
#[cfg(not(test))]
pub(crate) fn save_condition(e: &mut Engine, script: u32) {
    nvse::lambda::save_variables(e, script);
}

#[cfg(not(test))]
fn unsave_condition(e: &mut Engine, script: u32) {
    nvse::lambda::unsave_variables(e, script);
}

// The unit tests count the saves and unsaves instead (no script runs in them).
#[cfg(test)]
thread_local! {
    pub(crate) static SAVED: std::cell::RefCell<Vec<(u32, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn save_condition(_: &mut Engine, script: u32) {
    SAVED.with(|s| s.borrow_mut().push((script, true)));
}

#[cfg(test)]
fn unsave_condition(_: &mut Engine, script: u32) {
    SAVED.with(|s| s.borrow_mut().push((script, false)));
}

pub(crate) fn set_watched(e: &mut Engine, count: usize) {
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    e.ext_free::<Active>()
        .watched
        .store(count, Ordering::Relaxed);
}

pub(crate) fn sync_queued(e: &mut Engine) {
    let count: usize = e
        .ext::<State>()
        .anims
        .values()
        .map(|a| a.queued.len())
        .sum();
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    e.ext_free::<Active>()
        .queued
        .store(count, Ordering::Relaxed);
}

pub(crate) fn set_cached(e: &mut Engine, count: usize) {
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    e.ext_free::<Active>()
        .cached
        .store(count, Ordering::Relaxed);
}

#[cfg(test)]
mod test_support;

// The unit tests' own program: no other crate's functions are linked in.
#[cfg(test)]
engine_core::assemble!();
