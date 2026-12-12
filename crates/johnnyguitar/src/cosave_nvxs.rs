//! nv-rs's own: the misc stats of a co-save written by the fork's earlier JohnnyGuitar crate
//! (`crates/jg`), read into JohnnyGuitar's misc stats at a load.
//!
//! Before JohnnyGuitar's own section layout was translated, the fork saved the extra misc stats
//! under JohnnyGuitar's opcode base in a record of its own, type `NVXS` version 1: a count (u32),
//! then for each stat the length of its name (u32), the name's bytes and its value (i32),
//! little-endian. JohnnyGuitar's record is `JGMS` (u16 count and lengths), so without this a save
//! made with the earlier crate would load with every counter at 0. A load reads the `NVXS` record
//! only when the section has no `JGMS` record (a save written since holds the newer values); as a
//! `JGMS` record, it gives a value only to a stat already made ([`misc_stats::set_made`]). The
//! record is never carried: the next save writes the counters as `JGMS`. A record cut short or
//! inconsistent gives nothing, as the earlier crate read it.

use crate::systems::misc_stats;
use engine_core::prelude::*;

/// The earlier crate's record type (`'NVXS'`) and version.
pub const KIND: u32 = nvse::cosave::tag(b"NVXS");
pub const VERSION: u32 = 1;

/// Whether a record of the section is the earlier crate's misc stats.
pub fn is_legacy(kind: u32, version: u32) -> bool {
    kind == KIND && version == VERSION
}

/// The record's stats, in their saved order; `None` for bytes that are not a whole record.
pub fn decode(bytes: &[u8]) -> Option<Vec<(Vec<u8>, i32)>> {
    fn word(bytes: &[u8], at: &mut usize) -> Option<[u8; 4]> {
        let w = bytes.get(*at..at.checked_add(4)?)?.try_into().ok()?;
        *at += 4;
        Some(w)
    }
    let mut at = 0;
    let count = u32::from_le_bytes(word(bytes, &mut at)?);
    let mut stats = Vec::new();
    for _ in 0..count {
        let len = u32::from_le_bytes(word(bytes, &mut at)?) as usize;
        let name = bytes.get(at..at.checked_add(len)?)?.to_vec();
        at += len;
        let value = i32::from_le_bytes(word(bytes, &mut at)?);
        stats.push((name, value));
    }
    (at == bytes.len()).then_some(stats)
}

/// The record's values given to the stats that are made.
pub fn apply(e: &Engine, bytes: &[u8]) {
    for (name, value) in decode(bytes).unwrap_or_default() {
        misc_stats::set_made(e, &name, value);
    }
}

#[cfg(test)]
#[path = "cosave_nvxs_tests.rs"]
mod tests;
