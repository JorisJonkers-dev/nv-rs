// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's animation switches: the sequences one Animation eases in and out between two of its
//! updates, declared by whoever switched them.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `anim_switch.cpp`
//! (`AnimSwitch::Current`, `Add`, `Join`, `CoverEaseIns`, `Of`, `GetEaseEnd`), `ease.cpp`
//! (`Eases::GetSpinner`, `Find`, `Get`, `IsRising`, `IsEasing`, `Ease::At`) and
//! `sequence_extradata.h` (`SequenceExtraDatas::Get`, `GetOrCreate`).
//!
//! A switch is numbered per animated node (the managers' target) and lasts while the Animation's
//! time stands still: the first `Current` after its time moved opens the next one. `Add` makes a
//! sequence that is easing in or out a member (its ease record names the switch), then stretches
//! the switch's ease-outs that make way for its ease-ins to end with the last ease-in.
//!
//! What is here is what the script commands reach. kNVSE's own switches (`EaseOut`, `EaseIn`,
//! `TakeOver`, its hooks in `Animation::StartGroup`), the ease curves (`BlendCurves`) and the
//! blend that reads a switch (`BlendTransitions`, `PoseBlendFixes`) are not built: the records
//! are kept so they can be.

use crate::playing::{ANIMATION_MANAGER, ANIMATION_TIME_PASSED, SEQUENCE_OWNER, SEQUENCE_STATE};
use crate::State;
use engine_core::prelude::*;

/// `NiTimeController +0x2c`: its target (`m_pkTarget`).
pub(crate) const CONTROLLER_TARGET: u32 = 0x2c;
/// `NiControllerManager +0x44`: its active sequences (`NiTSet`: items, capacity, count at `+8`).
pub(crate) const MANAGER_ACTIVE: u32 = 0x44;
/// `NiControllerSequence +0x4c` and `+0x50`: the window of its ease (`m_fStartTime`,
/// `m_fEndTime`), `-NI_INFINITY` before its first update.
pub(crate) const SEQUENCE_START_TIME: u32 = 0x4c;
pub(crate) const SEQUENCE_END_TIME: u32 = 0x50;
/// `NiControllerSequence::AnimState`.
pub(crate) const EASE_IN: u32 = 2;
pub(crate) const EASE_OUT: u32 = 3;
pub(crate) const TRANS_SOURCE: u32 = 4;
pub(crate) const TRANS_DEST: u32 = 5;

/// The switch an animated node's Animation is making (`kAnimationExtraData::OpenSwitch`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Open {
    pub manager: u32,
    pub id: u32,
    pub time: f32,
}

/// The ease a sequence is in or was last in (`Ease`, the fields the switches use).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ease {
    /// The state the sequence was eased into.
    pub state: u32,
    /// The switch that eased it; 0 when none declared it.
    pub switch: u32,
    /// The engine's spinner where the ease starts.
    pub from_spinner: f32,
    /// It eases out to make way for its switch's ease-ins (`bMakesWay`; set by `TakeOver`).
    pub makes_way: bool,
    /// The switch's curve was resolved for it (`bCurveResolved`; read by `BlendCurves`).
    pub curve_resolved: bool,
}

/// What kNVSE keeps for a sequence of a manager (`SequenceExtraData`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SequenceData {
    pub ease: Ease,
    pub additive: Option<crate::additive::Metadata>,
}

/// A switch (`AnimSwitch`): its manager, its number (0: the Animation has no manager or node to
/// keep it on) and the Animation's time when it began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Switch {
    pub manager: u32,
    pub id: u32,
    pub time: f32,
}

/// `Eases::IsRising`: easing in or the destination of a transition.
fn is_rising(state: u32) -> bool {
    state == EASE_IN || state == TRANS_DEST
}

/// `Eases::IsEasing`.
fn is_easing(state: u32) -> bool {
    is_rising(state) || state == EASE_OUT || state == TRANS_SOURCE
}

/// `Eases::GetSpinner(sequence, time)`: how far the ease is at `time`, rising 0 to 1 or falling
/// 1 to 0; its start value before the sequence's first update.
pub(crate) fn spinner(e: &Engine, sequence: u32, time: f32) -> f32 {
    let rising = is_rising(e.mem.u32(sequence + SEQUENCE_STATE));
    let start = e.mem.f32(sequence + SEQUENCE_START_TIME);
    if start == -f32::MAX {
        return if rising { 0.0 } else { 1.0 };
    }
    let length = e.mem.f32(sequence + SEQUENCE_END_TIME) - start;
    let passed = if length > 0.0 {
        ((time - start) / length).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if rising {
        passed
    } else {
        1.0 - passed
    }
}

/// `GetEaseEnd`: when the ease ends in the owner's time; the duration from `time` before the
/// sequence's first update.
fn ease_end(e: &Engine, sequence: u32, time: f32) -> f32 {
    let end = e.mem.f32(sequence + SEQUENCE_END_TIME);
    if e.mem.f32(sequence + SEQUENCE_START_TIME) == -f32::MAX {
        time + end
    } else {
        end
    }
}

/// The key of a sequence's data: its manager and itself; `None` when it has no manager or the
/// manager no target (`SequenceExtraDatas::GetOrCreate` answers null then).
pub(crate) fn key_of(e: &Engine, sequence: u32) -> Option<(u32, u32)> {
    if sequence == 0 {
        return None;
    }
    let manager = e.mem.u32(sequence + SEQUENCE_OWNER);
    if manager == 0 || e.mem.u32(manager + CONTROLLER_TARGET) == 0 {
        return None;
    }
    Some((manager, sequence))
}

/// `SequenceExtraDatas::Get`.
pub(crate) fn data(e: &mut Engine, sequence: u32) -> Option<SequenceData> {
    let key = key_of(e, sequence)?;
    e.ext::<State>().sequences.get(&key).cloned()
}

/// `SequenceExtraDatas::GetOrCreate`, changed by `f`; false when the sequence can have none.
pub(crate) fn with_data(e: &mut Engine, sequence: u32, f: impl FnOnce(&mut SequenceData)) -> bool {
    let Some(key) = key_of(e, sequence) else {
        return false;
    };
    f(e.ext::<State>().sequences.entry(key).or_default());
    true
}

/// The active sequences of a manager, in the set's order.
pub(crate) fn active(e: &Engine, manager: u32) -> Vec<u32> {
    let items = e.mem.u32(manager + MANAGER_ACTIVE);
    let count = e.mem.u32(manager + MANAGER_ACTIVE + 8);
    (0..count).map(|i| e.mem.u32(items + 4 * i)).collect()
}

/// `Eases::Find`: the ease record of a sequence that is easing, when it is of the state it is in.
fn find(e: &mut Engine, sequence: u32) -> Option<Ease> {
    let state = e.mem.u32(sequence + SEQUENCE_STATE);
    if !is_easing(state) {
        return None;
    }
    data(e, sequence)
        .map(|d| d.ease)
        .filter(|ease| ease.state == state)
}

/// `AnimSwitch::Of`: the switch that eased the sequence into its state, 0 for none.
pub fn of(e: &mut Engine, sequence: u32) -> u32 {
    find(e, sequence).map_or(0, |ease| ease.switch)
}

/// `AnimSwitch::Current(animData)`: the switch the Animation makes now, a new one once its time
/// moved on (numbers skip 0).
pub fn current(e: &mut Engine, animation: u32) -> Switch {
    let none = Switch {
        manager: 0,
        id: 0,
        time: 0.0,
    };
    if animation == 0 {
        return none;
    }
    let manager = e.mem.u32(animation + ANIMATION_MANAGER);
    let target = if manager == 0 {
        0
    } else {
        e.mem.u32(manager + CONTROLLER_TARGET)
    };
    if target == 0 {
        return none;
    }
    remember(e, animation, manager);
    let time = e.mem.f32(animation + ANIMATION_TIME_PASSED);
    let open = e.ext::<State>().switches.entry(target).or_default();
    if open.manager != manager || open.time != time {
        open.manager = manager;
        open.time = time;
        open.id = open.id.wrapping_add(1);
        if open.id == 0 {
            open.id = 1;
        }
    }
    Switch {
        manager,
        id: open.id,
        time,
    }
}

impl Switch {
    /// `AnimSwitch::Add`: a sequence something else eased in or out for this switch.
    pub fn add(self, e: &mut Engine, sequence: u32) {
        if self.join(e, sequence) {
            self.cover_ease_ins(e);
        }
    }

    /// `AnimSwitch::Join`: the sequence a member, when it is this manager's and easing.
    fn join(self, e: &mut Engine, sequence: u32) -> bool {
        if self.id == 0 || sequence == 0 || e.mem.u32(sequence + SEQUENCE_OWNER) != self.manager {
            return false;
        }
        let state = e.mem.u32(sequence + SEQUENCE_STATE);
        if state != EASE_IN && state != EASE_OUT {
            return false;
        }
        let at = spinner(e, sequence, self.time);
        let id = self.id;
        with_data(e, sequence, |d| {
            // `Eases::Get`: a record for the state it is in, from the spinner where it is.
            if d.ease.state != state {
                d.ease = Ease {
                    state,
                    from_spinner: at,
                    ..Ease::default()
                };
            }
            if d.ease.switch != id {
                d.ease.switch = id;
                d.ease.curve_resolved = false;
            }
        })
    }

    /// `AnimSwitch::CoverEaseIns`: the ease-outs that make way for this switch's ease-ins end
    /// with the last of them, from the weight they have.
    fn cover_ease_ins(self, e: &mut Engine) {
        let sequences = active(e, self.manager);
        let mut last = -f32::MAX;
        for &s in &sequences {
            if s != 0 && e.mem.u32(s + SEQUENCE_STATE) == EASE_IN && of(e, s) == self.id {
                last = last.max(ease_end(e, s, self.time));
            }
        }
        if last == -f32::MAX {
            return;
        }
        for s in sequences {
            if s == 0 || e.mem.u32(s + SEQUENCE_STATE) != EASE_OUT {
                continue;
            }
            let Some(ease) = find(e, s) else {
                continue;
            };
            if ease.switch != self.id || !ease.makes_way || ease_end(e, s, self.time) >= last {
                continue;
            }
            if e.mem.f32(s + SEQUENCE_START_TIME) == -f32::MAX {
                // Not updated since it was eased out: the window is still its length.
                e.mem.set_f32(s + SEQUENCE_END_TIME, last - self.time);
                continue;
            }
            let at = spinner(e, s, self.time);
            if at <= 0.0 {
                continue;
            }
            // The spinner stays where it is and reaches 0 at the new end.
            e.mem.set_f32(s + SEQUENCE_END_TIME, last);
            e.mem
                .set_f32(s + SEQUENCE_START_TIME, last - (last - self.time) / at);
        }
    }
}

/// Notes the Animation's manager, whose sequences' data goes with the Animation.
pub(crate) fn remember(e: &mut Engine, animation: u32, manager: u32) {
    if animation != 0 && manager != 0 {
        e.ext::<State>().managers.insert(animation, manager);
    }
}

/// Drops the data kept for the sequences of the Animation's manager and its node's switch (the
/// manager let go or replaced: `SequenceExtraDatas::Delete` for each, the node's extra data with
/// it).
pub(crate) fn forget_animation(e: &mut Engine, animation: u32) {
    let s = e.ext::<State>();
    let Some(manager) = s.managers.remove(&animation) else {
        return;
    };
    s.sequences.retain(|&(m, _), _| m != manager);
    s.switches.retain(|_, open| open.manager != manager);
}

#[cfg(test)]
#[path = "switch_tests.rs"]
mod tests;
