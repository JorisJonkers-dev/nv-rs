// SPDX-License-Identifier: GPL-3.0-only
//! Animation paths in one case: a sequence named after its `.kf` file carries the name in lower
//! case, and is asked for in lower case.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `hooks.cpp` (`ApplyHooks`): the
//! hook on `BSAnimGroupSequence::SetSequenceName` at `0x43B99A` (the KF model's finish), the hook
//! on the map lookup of `NiControllerManager::GetSequenceByName` at `0x47A53C`, and the four
//! `strstr` calls of the actor's locomotion check (`0x8B79EC`, `0x8B7A05`, `0x8B7A1E`,
//! `0x8B7A37`) replaced by `stristr`.
//!
//! Why kNVSE has them: the manager's name map hashes a name as it is spelled and compares
//! without case, so a name spelled in another case is in another bucket and is not found. The
//! game names a sequence with the path its KF model was first loaded under, in the case the
//! game built it; kNVSE's commands and override files ask in lower case
//! (`FindActiveAnimationByPath`). With every `.kf` name in lower case both meet
//! (nv-rs#1365: `IsAnimQueued` answered 0 for a sequence `QueueNextAnim` had just queued,
//! because the lookup did not find the game's own sequence of that file).

use crate::playing::with_fixed_string;
use engine_core::extend::{Owner, SiteSlot};
use engine_core::prelude::*;

/// The seam at the KF model's last call, which names the sequence after the file (`0043b7e0`).
pub const SEQUENCE_NAMED: SiteSlot = SiteSlot::new(Owner::Knvse, 0x0043_b99a);
/// The seam at the map lookup of the manager's sequence by name (`0047a520`).
pub const SEQUENCE_BY_NAME: SiteSlot = SiteSlot::new(Owner::Knvse, 0x0047_a53c);
/// The seam at the locomotion check's four searches of a sequence's name (`008b78c0`).
pub const NAME_SEARCHED: SiteSlot = SiteSlot::new(Owner::Knvse, 0x008b_79ec);

/// `NiControllerSequence::SetName` (`0043b9f0`, thiscall: the name's `NiFixedString`).
pub(crate) const SEQUENCE_SET_NAME: u32 = 0x0043_b9f0;
/// The string maps' lookup (`00853130`, thiscall: key, where the value goes).
pub(crate) const MAP_GET_AT: u32 = 0x0085_3130;
/// What kNVSE's buffer takes (`sv::stack_string<0x400>`, with the terminator).
const NAME_MAX: usize = 0x3ff;

/// The text at `at` as kNVSE's buffer holds it, in lower case, when it ends `.kf` (any case)
/// and is not in lower case already; `None` for a text the hooks leave as it is.
fn lowered_kf_name(e: &Engine, at: u32) -> Option<Vec<u8>> {
    if at == 0 {
        return None;
    }
    let mut name = e.mem.cstr(at).to_vec();
    name.truncate(NAME_MAX);
    let kf = name.len() >= 3 && name[name.len() - 3..].eq_ignore_ascii_case(b".kf");
    if !kf || !name.iter().any(u8::is_ascii_uppercase) {
        return None;
    }
    name.make_ascii_lowercase();
    Some(name)
}

/// The handler of [`SEQUENCE_NAMED`]: words `[sequence, the name's NiFixedString]`. A name that
/// ends `.kf` is given to the sequence in lower case; any other is left to the exe's call.
pub fn sequence_named(e: &mut Engine, words: &[u32]) -> Option<u32> {
    let (sequence, fixed) = (words[0], words[1]);
    let name = lowered_kf_name(e, e.mem.u32(fixed))?;
    with_fixed_string(e, &name, |e, lower| {
        e.call(SEQUENCE_SET_NAME, &args![sequence, lower]);
    });
    Some(0)
}

/// The handler of [`SEQUENCE_BY_NAME`]: words `[map, key, where the value goes]`. A key that
/// ends `.kf` is looked up in lower case (the answer is the lookup's); any other is left to the
/// exe's call.
pub fn sequence_by_name(e: &mut Engine, words: &[u32]) -> Option<u32> {
    let (map, key, out) = (words[0], words[1], words[2]);
    let name = lowered_kf_name(e, key)?;
    let size = (name.len() as u32 + 4) & !3;
    Some(e.with_stack(size, |e, at| {
        e.mem.write(at.addr(), &name);
        e.mem.set_u8(at.addr() + name.len() as u32, 0);
        e.call(MAP_GET_AT, &args![map, at.addr(), out]).u32() & 0xff
    }))
}

/// The handler of [`NAME_SEARCHED`]: words `[text, piece]`. kNVSE's `stristr`: where `piece` is
/// in `text` without case (ASCII), 0 for nowhere; an empty piece is at the start.
pub fn name_searched(e: &mut Engine, words: &[u32]) -> Option<u32> {
    let (text, piece) = (words[0], words[1]);
    let hay = e.mem.cstr(text).to_vec();
    let needle = e.mem.cstr(piece).to_vec();
    if needle.is_empty() {
        return Some(text);
    }
    let at = hay
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(&needle));
    Some(at.map_or(0, |i| text + i as u32))
}

#[cfg(test)]
#[path = "sequence_names_tests.rs"]
mod tests;
