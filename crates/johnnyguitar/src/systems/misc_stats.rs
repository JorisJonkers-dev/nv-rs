//! JohnnyGuitar's extra misc stats (`JG/internal/JG/ExtraMiscStats.cpp`): named counters a script
//! makes (`InitExtraMiscStat`), raises (`ModExtraMiscStat`) and reads (`GetExtraMiscStat`), the
//! names compared byte for byte. A name stays made for the whole run; a new game and a load about
//! to start put every value back to 0. They are saved in JohnnyGuitar's co-save section, record
//! `JGMS`: a count, then each stat's name length, name and value. A load gives a saved value only
//! to a stat already made, so a mod makes its stats at the main menu; the others are dropped. The
//! section's other records are [`crate::cosave`]'s.
//!
//! Not translated: JohnnyGuitar's own Pip-Boy list of general stats (`UpdateMiscStatList`, the
//! list's filter and the replaced callback at `0x7DDAB1`). nv-rs's own instead: the fork's Stats
//! menu adds a row per stat after the game's own through three natives
//! ([`engine_core::extend::EXTRA_MISC_STAT_COUNT`] and the two beside it, nv-rs#307), registered
//! here as the fork's earlier JohnnyGuitar crate did.

use crate::cosave::{kind, VERSION};
use engine_core::prelude::*;
use nvse::cosave::{OutOfRange, Reader};
use nvse::plugins::Records;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    /// Every stat made, with its value (`availableMiscStats` and `miscStatMap`, whose names are
    /// always the same).
    values: BTreeMap<Vec<u8>, i32>,
}

#[derive(Default)]
pub struct MiscStats(Mutex<State>);

fn state(e: &Engine) -> std::sync::MutexGuard<'_, State> {
    e.ext_get::<MiscStats>()
        .expect("JohnnyGuitar's misc stats, made at its install")
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

pub fn install(e: &mut Engine) {
    e.ext_free::<MiscStats>();
    install_stat_rows(e);
}

/// nv-rs's own: the three natives the fork's Stats menu asks for the rows after the game's own
/// (nv-rs#307): how many stats are made, and the name and value of the one at an index (in name
/// order).
fn install_stat_rows(e: &mut Engine) {
    use engine_core::extend::{EXTRA_MISC_STAT_COUNT, EXTRA_MISC_STAT_NAME, EXTRA_MISC_STAT_VALUE};
    e.register(EXTRA_MISC_STAT_COUNT, |e, _| {
        (state(e).values.len() as u32).into_ret()
    });
    e.register(EXTRA_MISC_STAT_NAME, |e, w| {
        let at = w.first().copied().unwrap_or(u32::MAX) as usize;
        let name = state(e).values.keys().nth(at).cloned();
        match name {
            Some(name) => nvse::table::guest_str(e, &name).into_ret(),
            None => 0u32.into_ret(),
        }
    });
    e.register(EXTRA_MISC_STAT_VALUE, |e, w| {
        let at = w.first().copied().unwrap_or(u32::MAX) as usize;
        (state(e).values.values().nth(at).copied().unwrap_or(0) as u32).into_ret()
    });
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp: Reset.
/// Every stat's value back to 0. Nothing without JohnnyGuitar's stats.
pub fn reset(e: &mut Engine) {
    let Some(stats) = e.ext_get::<MiscStats>() else {
        return;
    };
    let mut s = stats.0.lock().unwrap_or_else(|p| p.into_inner());
    s.values.values_mut().for_each(|v| *v = 0);
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp: InitStat.
/// Makes the stat `name`, at 0; false when it was made before, its value kept.
pub fn init(e: &Engine, name: &[u8]) -> bool {
    let mut s = state(e);
    if s.values.contains_key(name) {
        return false;
    }
    s.values.insert(name.to_vec(), 0);
    true
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp: ModStat.
/// Adds `by` to the stat `name`; false for a stat not made.
pub fn modify(e: &Engine, name: &[u8], by: i32) -> bool {
    match state(e).values.get_mut(name) {
        Some(value) => {
            *value = value.wrapping_add(by);
            true
        }
        None => false,
    }
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp: GetStat.
/// The stat's value, -1 for a stat not made.
pub fn get(e: &Engine, name: &[u8]) -> i32 {
    state(e).values.get(name).copied().unwrap_or(-1)
}

/// nv-rs's own: the stat `name` set to `value` when it is made (`SetStat`'s rule), for the
/// earlier fork crate's record ([`crate::cosave::nvxs`]); false for a stat not made.
pub fn set_made(e: &Engine, name: &[u8], value: i32) -> bool {
    match state(e).values.get_mut(name) {
        Some(v) => {
            *v = value;
            true
        }
        None => false,
    }
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp:
// SerializeData.
/// The `JGMS` record when a stat is made: the count, then each stat's name length, name and value.
pub fn serialize(e: &Engine, r: &mut Records) {
    let s = state(e);
    if s.values.is_empty() {
        return;
    }
    r.open(kind::MISC_STATS, VERSION);
    r.u16(s.values.len() as u16);
    for (name, &value) in &s.values {
        r.u16(name.len() as u16);
        r.data(name);
        r.u32(value as u32);
    }
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/internal/JG/ExtraMiscStats.cpp:
// DeserializeData and SetStat.
/// The record's data: each saved value given to a stat that is made.
pub fn deserialize(e: &Engine, r: &mut Reader) -> Result<(), OutOfRange> {
    for _ in 0..r.read16()? {
        let length = r.read16()?;
        let name = r.read_data(u32::from(length))?;
        let saved = r.read32()? as i32;
        if let Some(value) = state(e).values.get_mut(&name) {
            *value = saved;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "misc_stats_tests.rs"]
mod tests;
