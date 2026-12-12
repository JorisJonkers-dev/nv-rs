// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's registry of override sets.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `anim_overrides.cpp`
//! (`Overrides::Register`, `DisableForm`, `CopyForm`, `Clear`, `CollectCandidates`,
//! `CollectFormPaths`, `ReplaceCondition`, `Complete`) and the types of `anim_overrides.h`
//! (`SavedAnims`, `AnimPath`, `FolderCondition`, `OverrideOrigin`, `Overrides::Source`).
//!
//! A set is the files registered together for one group of one identifier (a form, a mod index or
//! every actor) that play under the same conditions: their random or ordered variants. Sets are
//! kept per point of view, identifier and full group id, as a stack with the set registered (or
//! registered again) last on top. A set is never freed until [`Registry::clear`]: the seam keeps
//! set ids, and a replaced set is only retired.
//!
//! Not built here: the user's choices of kNVSE's in-game menu and its `OverridePrefs` file (origin
//! ranks, disabled origins and files). Every origin has the same rank, so a stack is in
//! registration order, as kNVSE's is until the user orders origins.

use crate::names;
use std::collections::{BTreeMap, BTreeSet};

/// `Overrides::kEveryone`: the mod index of every actor.
pub const EVERYONE: u32 = 0xff;
/// `Overrides::kInvalidGroupId`.
pub const INVALID_GROUP: u16 = 0xffff;

/// Who a set is for: a form id, or with `is_mod` a mod index ([`EVERYONE`]: any actor).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ident {
    pub id: u32,
    pub is_mod: bool,
}

impl Ident {
    pub const EVERYONE: Ident = Ident {
        id: EVERYONE,
        is_mod: true,
    };

    pub fn form(id: u32) -> Ident {
        Ident { id, is_mod: false }
    }

    pub fn module(index: u32) -> Ident {
        Ident {
            id: index,
            is_mod: true,
        }
    }
}

/// The subfolder of `_male` or `_1stperson` a file is in (`FolderCondition`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FolderCondition {
    #[default]
    None,
    Male,
    Female,
    Mod1,
    Mod2,
    Mod3,
    Hurt,
    Human,
}

/// One file of a set (`AnimPath`): its path relative to `Data\Meshes`, lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimPath {
    pub path: Vec<u8>,
    pub partial_reload: bool,
    pub start: bool,
    pub stop: bool,
    pub ammo_swap: bool,
}

/// Where sets were registered from (`OverrideOrigin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginKind {
    /// `AnimGroupOverride\<mod>` or `AnimGroupOverride\<mod>\<form id>`.
    ModFolder,
    /// A folder a JSON file lists.
    Json,
    /// A script command.
    Script,
    /// Another plugin, through kNVSE's exports.
    Plugin,
}

/// An origin: its kind and name (the folder relative to `AnimGroupOverride`, or
/// `script: <mod>`), and for a JSON entry its file and priority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub kind: OriginKind,
    pub name: Vec<u8>,
    pub json_file: Vec<u8>,
    pub json_priority: i32,
}

impl Origin {
    pub fn new(kind: OriginKind, name: &[u8]) -> Origin {
        Origin {
            kind,
            name: name.to_vec(),
            json_file: Vec::new(),
            json_priority: 0,
        }
    }
}

/// An override set (`SavedAnims`).
#[derive(Clone, Debug, Default)]
pub struct Set {
    pub anims: Vec<AnimPath>,
    /// The `_additive` file, empty for none.
    pub additive: Vec<u8>,
    /// The condition as text (a JSON entry's), compiled on first use.
    pub condition_text: Vec<u8>,
    /// The condition script: given at registration, or compiled from the text; 0 for none yet.
    pub condition: u32,
    /// The text did not compile: the set never plays.
    pub condition_failed: bool,
    pub origin: Option<Origin>,
    /// Registration counter: orders a stack.
    pub sequence: u32,
    pub folder: FolderCondition,
    pub has_order: bool,
    pub poll: bool,
    pub match_base: bool,
    pub has_transitions: bool,
    pub has_partial_reload: bool,
    pub has_ammo_swap: bool,
    /// Disabled by a script command, or retired for a copy with another condition.
    pub disabled: bool,
}

impl Set {
    /// `SavedAnims::IsEnabled` without the user's choices.
    pub fn is_enabled(&self) -> bool {
        !self.disabled
    }

    /// Whether the set has a condition (a script or a text).
    pub fn has_condition(&self) -> bool {
        self.condition != 0 || !self.condition_text.is_empty()
    }
}

/// A set's place in the registry.
pub type SetId = usize;

/// Who a batch of files is for and the conditions its sets play under (`Overrides::Source`).
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub ident: Option<Ident>,
    pub condition: u32,
    pub condition_text: Vec<u8>,
    pub poll: bool,
    pub match_base: bool,
    /// A file already registered keeps the condition of its set (the override folders).
    pub keep_condition: bool,
    pub origin: Option<Origin>,
}

impl Source {
    /// The identifier, every actor when none is given.
    pub fn ident(&self) -> Ident {
        self.ident.unwrap_or(Ident::EVERYONE)
    }
}

/// One file of a batch (`Overrides::File`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Relative to `Data\Meshes`, any case.
    pub path: Vec<u8>,
    pub first_person: bool,
}

/// The forms an actor's sets are looked up under (`Overrides::Identity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub actor: u32,
    pub weapon: u32,
    pub base_form: u32,
    pub race: u32,
    pub actor_base: u32,
}

/// What a problem was found in (`Overrides::Problem::Kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    Files,
    Condition,
    Load,
}

/// The registry (`Overrides`' state).
#[derive(Debug, Default)]
pub struct Registry {
    sets: Vec<Set>,
    /// By (first person, identifier, full group id): the sets, the one tried last first.
    stacks: BTreeMap<(bool, Ident, u16), Vec<SetId>>,
    /// The (first person, group) pairs any set was ever registered for (`s_groups`).
    groups: BTreeSet<(bool, u16)>,
    /// Sets replaced by a copy with another condition (`s_retiredSets`).
    retired: Vec<SetId>,
    /// Base path to the custom anim group files of it (`s_customGroupPaths`).
    custom: BTreeMap<Vec<u8>, Vec<Vec<u8>>>,
    sequence: u32,
    generation: u32,
    any_polled: bool,
    /// Problems found, each once (`Overrides::ReportProblem`).
    pub problems: Vec<(ProblemKind, Vec<u8>)>,
}

/// `HasCondition`: whether the set plays under the source's condition. A text decides by itself.
fn has_condition(set: &Set, source: &Source) -> bool {
    if !set.condition_text.is_empty() || !source.condition_text.is_empty() {
        return set.condition_text == source.condition_text;
    }
    set.condition == source.condition
}

/// `IsCopyOf`: the same files, played the same way.
fn is_copy_of(copy: &Set, set: &Set) -> bool {
    copy.additive == set.additive
        && copy.folder == set.folder
        && copy.poll == set.poll
        && copy.match_base == set.match_base
        && copy.anims.len() == set.anims.len()
        && copy
            .anims
            .iter()
            .zip(&set.anims)
            .all(|(a, b)| a.path == b.path)
}

/// `Complete`: what the names of a set's files say, once it has them all.
fn complete(set: &mut Set) {
    for anim in &mut set.anims {
        let stem = names::stem(&anim.path);
        if names::contains_ci(stem, b"_order_") {
            set.has_order = true;
        }
        if names::contains_ci(stem, b"_partial") {
            anim.partial_reload = true;
            set.has_partial_reload = true;
        }
        if names::contains_ci(stem, b"_ammo_swap") {
            anim.ammo_swap = true;
            set.has_ammo_swap = true;
        }
    }
    if set.has_order {
        set.anims.sort_by(|a, b| a.path.cmp(&b.path));
    }
}

impl Registry {
    /// The set of an id.
    pub fn set(&self, id: SetId) -> &Set {
        &self.sets[id]
    }

    /// The set of an id, to change what may change after it is published (its compiled condition).
    pub fn set_mut(&mut self, id: SetId) -> &mut Set {
        &mut self.sets[id]
    }

    /// Every set ever made (retired ones too), by id.
    pub fn sets(&self) -> &[Set] {
        &self.sets
    }

    /// How many stacked sets there are (the retired ones not counted).
    pub fn len(&self) -> usize {
        self.stacks.values().map(Vec::len).sum()
    }

    /// No set on any stack.
    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    /// A stack, the set tried first on top (last).
    pub fn stack(&self, first_person: bool, ident: Ident, group: u16) -> &[SetId] {
        self.stacks
            .get(&(first_person, ident, group))
            .map_or(&[][..], Vec::as_slice)
    }

    /// `Overrides::HasGroup`.
    pub fn has_group(&self, first_person: bool, group: u16) -> bool {
        self.groups.contains(&(first_person, group))
    }

    /// `Overrides::HasPolledSets`.
    pub fn has_polled_sets(&self) -> bool {
        self.any_polled
    }

    /// `Overrides::Generation`: bumped by every change.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// `Overrides::ReportProblem`: kept once.
    pub fn report(&mut self, kind: ProblemKind, text: &[u8]) {
        if !self.problems.iter().any(|(k, t)| *k == kind && t == text) {
            self.problems.push((kind, text.to_vec()));
        }
    }

    fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    fn order(&mut self, key: (bool, Ident, u16)) {
        if let Some(stack) = self.stacks.get_mut(&key) {
            let sets = &self.sets;
            stack.sort_by_key(|&id| sets[id].sequence);
        }
    }

    /// `RegisterCustomGroupPath`: a `<name>__<group>.kf` file is kept under its base path and
    /// belongs to no set; false for any other file.
    fn register_custom(&mut self, path: &[u8]) -> bool {
        if names::custom_group(path).is_empty() {
            return false;
        }
        let base = names::base_path(path);
        if base.is_empty() {
            return false;
        }
        let paths = self.custom.entry(base.to_vec()).or_default();
        if !paths.iter().any(|p| p == path) {
            paths.push(path.to_vec());
        }
        true
    }

    /// `Overrides::HasCustomGroupPaths`.
    pub fn has_custom_group_paths(&self, base: &[u8]) -> bool {
        self.custom.contains_key(base)
    }

    /// `Overrides::GetCustomGroupPaths`.
    pub fn custom_group_paths(&self, base: &[u8]) -> Vec<Vec<u8>> {
        self.custom.get(base).cloned().unwrap_or_default()
    }

    /// `ReplaceCondition`: the set at `slot` of its stack is replaced by a copy with the source's
    /// condition (a retired copy with that condition reused), the old one disabled and retired.
    fn replace_condition(&mut self, key: (bool, Ident, u16), slot: usize, source: &Source) {
        let old = self.stacks[&key][slot];
        let reused = self.retired.iter().position(|&r| {
            has_condition(&self.sets[r], source) && is_copy_of(&self.sets[r], &self.sets[old])
        });
        let new = match reused {
            Some(i) => self.retired.remove(i),
            None => {
                let o = &self.sets[old];
                let copy = Set {
                    anims: o.anims.clone(),
                    additive: o.additive.clone(),
                    folder: o.folder,
                    has_order: o.has_order,
                    poll: o.poll,
                    match_base: o.match_base,
                    has_transitions: o.has_transitions,
                    has_partial_reload: o.has_partial_reload,
                    has_ammo_swap: o.has_ammo_swap,
                    condition_text: source.condition_text.clone(),
                    condition: source.condition,
                    ..Set::default()
                };
                self.sets.push(copy);
                self.sets.len() - 1
            }
        };
        self.sets[new].origin = self.sets[old].origin.clone();
        self.sets[new].sequence = self.sets[old].sequence;
        self.sets[old].disabled = true;
        self.retired.push(old);
        self.stacks.get_mut(&key).expect("stack")[slot] = new;
    }

    /// `Overrides::Register`: registers the files as one batch. `group_of` gives a path's full
    /// group id ([`INVALID_GROUP`] for none: the file is left out). Files of one group and folder
    /// condition in a row become the variants of one new set. A file already registered (under
    /// that identifier, person and group) is enabled again and its set moves to the top; a
    /// different condition replaces the set with a copy unless the source keeps conditions. With
    /// `enable` false the sets holding the files are disabled instead. The number of files applied.
    pub fn register(
        &mut self,
        source: &Source,
        files: &[File],
        enable: bool,
        group_of: &mut dyn FnMut(&[u8]) -> u16,
    ) -> usize {
        let ident = source.ident();
        let entries: Vec<(Vec<u8>, u16, bool)> = files
            .iter()
            .filter_map(|f| {
                let path = names::lower(&f.path);
                let group = group_of(&path);
                (group != INVALID_GROUP).then_some((path, group, f.first_person))
            })
            .collect();
        // The set this batch made last for a (person, group).
        let mut open: Vec<(bool, u16, SetId)> = Vec::new();
        let mut new_sets = Vec::new();
        let mut touched = BTreeSet::new();
        let mut applied = 0;
        let mut changed = false;
        for (path, group, first_person) in entries {
            let key = (first_person, ident, group);
            let existing = self.stacks.get(&key).and_then(|stack| {
                stack.iter().position(|&id| {
                    let s = &self.sets[id];
                    s.additive == path || s.anims.iter().any(|a| a.path == path)
                })
            });
            if !enable {
                if let Some(slot) = existing {
                    let id = self.stacks[&key][slot];
                    if !self.sets[id].disabled {
                        self.sets[id].disabled = true;
                        changed = true;
                    }
                    applied += 1;
                }
                continue;
            }
            if let Some(slot) = existing {
                let id = self.stacks[&key][slot];
                if !source.keep_condition && !has_condition(&self.sets[id], source) {
                    self.replace_condition(key, slot, source);
                    changed = true;
                }
                let id = self.stacks[&key][slot];
                if self.sets[id].disabled {
                    self.sets[id].disabled = false;
                    changed = true;
                }
                self.sequence += 1;
                self.sets[id].sequence = self.sequence;
                if slot + 1 != self.stacks[&key].len() {
                    touched.insert(key);
                    changed = true;
                }
                applied += 1;
                continue;
            }
            if self.register_custom(&path) {
                applied += 1;
                continue;
            }
            let folder = names::folder_condition(&path);
            let at = open
                .iter()
                .position(|&(fp, g, _)| fp == first_person && g == group);
            let reuse = at.filter(|&i| self.sets[open[i].2].folder == folder);
            let id = match reuse {
                Some(i) => open[i].2,
                None => {
                    self.sequence += 1;
                    let set = Set {
                        origin: source.origin.clone(),
                        sequence: self.sequence,
                        folder,
                        match_base: source.match_base,
                        poll: source.poll,
                        condition_text: source.condition_text.clone(),
                        condition: source.condition,
                        ..Set::default()
                    };
                    if source.poll {
                        self.any_polled = true;
                    }
                    self.sets.push(set);
                    let id = self.sets.len() - 1;
                    self.stacks.entry(key).or_default().push(id);
                    touched.insert(key);
                    new_sets.push(id);
                    match at {
                        Some(i) => open[i].2 = id,
                        None => open.push((first_person, group, id)),
                    }
                    self.groups.insert((first_person, group));
                    id
                }
            };
            changed = true;
            applied += 1;
            let set = &mut self.sets[id];
            if names::stem(&path)
                .to_ascii_lowercase()
                .ends_with(b"_additive")
            {
                set.additive = path;
                continue;
            }
            // `TransitionAnims::TagPath`.
            let kind = names::transition(&path, group);
            let mut anim = AnimPath {
                path,
                ..AnimPath::default()
            };
            match kind {
                names::Transition::Start => {
                    anim.start = true;
                    set.has_transitions = true;
                }
                names::Transition::Stop => {
                    anim.stop = true;
                    set.has_transitions = true;
                }
                names::Transition::None => {}
            }
            set.anims.push(anim);
        }
        for key in touched {
            self.order(key);
        }
        for id in new_sets {
            complete(&mut self.sets[id]);
        }
        if changed {
            self.bump();
        }
        applied
    }

    /// `Overrides::DisableForm`: every set registered for the form disabled; whether there was any.
    pub fn disable_form(&mut self, form: u32) -> bool {
        let ident = Ident::form(form);
        let ids: Vec<SetId> = self
            .stacks
            .iter()
            .filter(|((_, i, _), _)| *i == ident)
            .flat_map(|(_, s)| s.iter().copied())
            .collect();
        for &id in &ids {
            self.sets[id].disabled = true;
        }
        if !ids.is_empty() {
            self.bump();
        }
        !ids.is_empty()
    }

    /// Every file of `form`'s sets (variants and additive files), both points of view.
    pub fn form_files(&self, form: u32) -> Vec<Vec<u8>> {
        self.stacks
            .iter()
            .filter(|((_, i, _), _)| *i == Ident::form(form))
            .flat_map(|(_, ids)| ids.iter())
            .flat_map(|&id| {
                let s = &self.sets[id];
                s.anims
                    .iter()
                    .map(|a| a.path.clone())
                    .chain((!s.additive.is_empty()).then(|| s.additive.clone()))
            })
            .collect()
    }

    /// `Overrides::CopyForm`: each set of one form registered as one batch for the other (first
    /// person first), with its condition, poll and match flags and origin; whether any file was.
    pub fn copy_form(
        &mut self,
        from: u32,
        to: u32,
        group_of: &mut dyn FnMut(&[u8]) -> u16,
    ) -> bool {
        let mut batches = Vec::new();
        for first_person in [true, false] {
            let keys: Vec<_> = self
                .stacks
                .keys()
                .filter(|(fp, i, _)| *fp == first_person && *i == Ident::form(from))
                .copied()
                .collect();
            for key in keys {
                for &id in &self.stacks[&key] {
                    let s = &self.sets[id];
                    let source = Source {
                        ident: Some(Ident::form(to)),
                        condition: s.condition,
                        condition_text: s.condition_text.clone(),
                        poll: s.poll,
                        match_base: s.match_base,
                        keep_condition: false,
                        origin: s.origin.clone(),
                    };
                    let mut files: Vec<File> = s
                        .anims
                        .iter()
                        .map(|a| File {
                            path: a.path.clone(),
                            first_person,
                        })
                        .collect();
                    if !s.additive.is_empty() {
                        files.push(File {
                            path: s.additive.clone(),
                            first_person,
                        });
                    }
                    batches.push((source, files));
                }
            }
        }
        let mut applied = 0;
        for (source, files) in batches {
            applied += self.register(&source, &files, true, group_of);
        }
        applied != 0
    }

    /// `Overrides::Clear`: every set dropped. The sets handed back (for what they hold).
    pub fn clear(&mut self) -> Vec<Set> {
        self.stacks.clear();
        self.groups.clear();
        self.custom.clear();
        self.retired.clear();
        self.problems.clear();
        self.any_polled = false;
        self.bump();
        std::mem::take(&mut self.sets)
    }

    /// `Overrides::CollectCandidates`: the sets that may apply to an actor's group, in the order
    /// they are tried: the stacks of its reference, weapon, base form, race and actor base (each
    /// form once, top first), then those of the mods these forms come from, then every actor's.
    pub fn candidates(&self, identity: &Identity, first_person: bool, group: u16) -> Vec<SetId> {
        let mut out = Vec::new();
        let forms = [
            identity.actor,
            identity.weapon,
            identity.base_form,
            identity.race,
            identity.actor_base,
        ];
        let mut tried: Vec<u32> = Vec::new();
        let mut mods: Vec<u32> = Vec::new();
        let append = |out: &mut Vec<SetId>, ident: Ident| {
            if let Some(stack) = self.stacks.get(&(first_person, ident, group)) {
                out.extend(stack.iter().rev());
            }
        };
        for form in forms {
            if form == 0 || tried.contains(&form) {
                continue;
            }
            tried.push(form);
            append(&mut out, Ident::form(form));
            let index = form >> 24;
            if !mods.contains(&index) {
                mods.push(index);
            }
        }
        if !mods.contains(&EVERYONE) {
            mods.push(EVERYONE);
        }
        for index in mods {
            append(&mut out, Ident::module(index));
        }
        out
    }

    /// `Overrides::CollectFormPaths` without the user's choices: the files of every enabled set of
    /// the form whose condition did not fail, `sex_ok` deciding the male, female and human folders.
    pub fn form_paths(
        &self,
        form: u32,
        first_person: bool,
        sex_ok: &mut dyn FnMut(FolderCondition) -> bool,
    ) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for ((fp, ident, _), stack) in &self.stacks {
            if *fp != first_person || *ident != Ident::form(form) {
                continue;
            }
            for &id in stack {
                let s = &self.sets[id];
                if !s.is_enabled() || s.condition_failed {
                    continue;
                }
                if matches!(
                    s.folder,
                    FolderCondition::Male | FolderCondition::Female | FolderCondition::Human
                ) && !sex_ok(s.folder)
                {
                    continue;
                }
                out.extend(s.anims.iter().map(|a| a.path.clone()));
                if !s.additive.is_empty() {
                    out.push(s.additive.clone());
                }
            }
        }
        out
    }

    /// The ids of every set holding a condition to compile (`CompileConditions`' list).
    pub fn waiting_conditions(&self) -> Vec<SetId> {
        self.stacks
            .values()
            .flatten()
            .copied()
            .filter(|&id| {
                let s = &self.sets[id];
                !s.condition_text.is_empty() && s.condition == 0 && !s.condition_failed
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
