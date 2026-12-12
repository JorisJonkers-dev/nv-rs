// SPDX-License-Identifier: GPL-3.0-only
//! What kNVSE reads from a file's path: its stem, the animation group its name says, the custom
//! group of a `<name>__<group>.kf` file, the folder conditions, and its hexadecimal form ids.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`): `string_view_util.h`
//! (`get_file_stem`), `commands_animation.cpp` (`GetBaseAnimGroupName`, `SimpleGroupNameToId`,
//! `GetAnimGroupId`, `GetAnimBasePath`, `ExtractCustomAnimGroupName`), `anim_overrides.cpp`
//! (`GetFolderCondition`), `transition_anims.cpp` (`GetPathKind`) and `utility_knvse.cpp`
//! (`HexStringToInt`).

use crate::registry::FolderCondition;

/// Anim group ids (`AnimGroupID`, checked against the exe's group table at `011977d8`).
pub mod group {
    pub const IDLE: u16 = 0x00;
    pub const DYNAMIC_IDLE: u16 = 0x01;
    pub const SPECIAL_IDLE: u16 = 0x02;
    pub const FORWARD: u16 = 0x03;
    pub const FAST_RIGHT: u16 = 0x0a;
    pub const TURN_RIGHT: u16 = 0x10;
    pub const AIM: u16 = 0x11;
    pub const AIM_IS: u16 = 0x14;
    pub const AIM_IS_DOWN: u16 = 0x16;
    pub const EQUIP: u16 = 0x18;
    pub const UNEQUIP: u16 = 0x19;
    pub const ATTACK_LEFT: u16 = 0x1a;
    pub const ATTACK_SPIN2_IS_DOWN: u16 = 0x5b;
    pub const PLACE_MINE: u16 = 0x66;
    pub const ATTACK_THROW8_IS_DOWN: u16 = 0xa7;
    pub const COUNTER: u16 = 0xa8;
    pub const RELOAD_W_START: u16 = 0xad;
    pub const RELOAD_A: u16 = 0xb1;
    pub const RELOAD_Z: u16 = 0xc7;
    pub const INVALID: u16 = 0xff;
}

/// `sv::get_file_stem`: the name between the last `\` or `/` and the last `.`; empty when either
/// is missing.
pub fn stem(path: &[u8]) -> &[u8] {
    let Some(slash) = path.iter().rposition(|&b| b == b'\\' || b == b'/') else {
        return b"";
    };
    let Some(dot) = path.iter().rposition(|&b| b == b'.') else {
        return b"";
    };
    if dot < slash + 1 {
        return b"";
    }
    &path[slash + 1..dot]
}

/// `sv::get_file_extension`: from the last `.` on (with it), empty for none.
pub fn extension(path: &[u8]) -> &[u8] {
    path.iter()
        .rposition(|&b| b == b'.')
        .map_or(&b""[..], |i| &path[i..])
}

/// Whether `needle` is in `haystack`, without case (`sv::contains_ci`, `FindStringPosCI`).
pub fn contains_ci(haystack: &[u8], needle: &[u8]) -> bool {
    find_ci(haystack, needle).is_some()
}

/// Where `needle` first is in `haystack`, without case.
pub fn find_ci(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
}

/// `ToLower`: ASCII lower case.
pub fn lower(path: &[u8]) -> Vec<u8> {
    path.to_ascii_lowercase()
}

/// `GetBaseAnimGroupName`: the name without a leading `pa`, a move type (`move_types`, the exe's
/// three names at `01197798`), then `mt` or a hand type (`hand_types`, the eleven at `011977a8`).
pub fn base_group_name<'a>(
    name: &'a [u8],
    move_types: &[Vec<u8>],
    hand_types: &[Vec<u8>],
) -> &'a [u8] {
    let mut n = name;
    if n.starts_with(b"pa") {
        n = &n[2..];
    }
    // `StartsWith` compares with case (`strncmp`).
    if let Some(m) = move_types.iter().find(|m| n.starts_with(m)) {
        n = &n[m.len()..];
    }
    if n.starts_with(b"mt") {
        n = &n[2..];
    } else if let Some(h) = hand_types.iter().find(|h| n.starts_with(h)) {
        n = &n[h.len()..];
    }
    n
}

/// `SimpleGroupNameToId`: the name up to its first `_`, then up to its first space, looked up
/// without case among the group names (`names`, the exe's table in group order); `INVALID` for none.
pub fn simple_group_id(name: &[u8], names: &[Vec<u8>]) -> u16 {
    let mut n = name;
    if let Some(i) = n.iter().position(|&b| b == b'_') {
        n = &n[..i];
    }
    if let Some(i) = n.iter().position(|&b| b == b' ') {
        n = &n[..i];
    }
    names
        .iter()
        .position(|g| g.eq_ignore_ascii_case(n))
        .map_or(group::INVALID, |i| i as u16)
}

/// `GetAnimBasePath`: the path up to and with the first `_1stperson`, else the first `_male`
/// (without case); empty for neither.
pub fn base_path(path: &[u8]) -> &[u8] {
    for it in [&b"_1stperson"[..], b"_male"] {
        if let Some(i) = find_ci(path, it) {
            return &path[..i + it.len()];
        }
    }
    b""
}

/// `ExtractCustomAnimGroupName`: what follows the first `__` of the stem, when something does.
pub fn custom_group(path: &[u8]) -> &[u8] {
    let s = stem(path);
    match s.windows(2).position(|w| w == b"__") {
        Some(i) if i + 2 < s.len() => &s[i + 2..],
        _ => b"",
    }
}

/// `GetFolderCondition`: the first of the condition folders the path is in (with case, as the
/// registry's paths are lower case).
pub fn folder_condition(path: &[u8]) -> FolderCondition {
    const FOLDERS: [(&[u8], FolderCondition); 7] = [
        (b"\\mod1\\", FolderCondition::Mod1),
        (b"\\mod2\\", FolderCondition::Mod2),
        (b"\\mod3\\", FolderCondition::Mod3),
        (b"\\hurt\\", FolderCondition::Hurt),
        (b"\\human\\", FolderCondition::Human),
        (b"\\male\\", FolderCondition::Male),
        (b"\\female\\", FolderCondition::Female),
    ];
    for (folder, condition) in FOLDERS {
        if path.windows(folder.len()).any(|w| w == folder) {
            return condition;
        }
    }
    FolderCondition::None
}

/// `TransitionAnims::IsGait` and `IsAimIS`: the groups a `_start` or `_stop` file is a transition of.
pub fn has_transitions(group_id: u16) -> bool {
    let base = group_id & 0xff;
    (group::FORWARD..=group::FAST_RIGHT).contains(&base) || base == group::AIM_IS
}

/// A file's transition kind (`TransitionAnims::GetPathKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    None,
    Start,
    Stop,
}

/// `GetPathKind`: for a gait or AimIS group, `_start` or `_stop` in the stem.
pub fn transition(path: &[u8], group_id: u16) -> Transition {
    if !has_transitions(group_id) {
        return Transition::None;
    }
    let s = stem(path);
    if contains_ci(s, b"_start") {
        Transition::Start
    } else if contains_ci(s, b"_stop") {
        Transition::Stop
    } else {
        Transition::None
    }
}

/// `HexStringToInt`: `strtoul(text, 16)` when it reads the whole text, else -1 (as `u32`, the
/// caller's "failed"). Leading white space, a sign and a `0x` are read as `strtoul` reads them;
/// a value past 32 bits is `ULONG_MAX`, so -1 as well.
pub fn hex_to_int(text: &[u8]) -> u32 {
    let mut i = 0;
    while i < text.len() && matches!(text[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut negative = false;
    if i < text.len() && (text[i] == b'+' || text[i] == b'-') {
        negative = text[i] == b'-';
        i += 1;
    }
    if text.len() >= i + 3
        && text[i] == b'0'
        && (text[i + 1] | 0x20) == b'x'
        && text[i + 2].is_ascii_hexdigit()
    {
        i += 2;
    }
    let digits_start = i;
    let mut value: u64 = 0;
    let mut overflow = false;
    while i < text.len() && text[i].is_ascii_hexdigit() {
        let d = (text[i] as char).to_digit(16).unwrap_or(0);
        value = value * 16 + u64::from(d);
        if value > u64::from(u32::MAX) {
            overflow = true;
        }
        i += 1;
    }
    if i == digits_start {
        // No conversion: the end pointer is the text's start, so it reads the whole text only
        // when the text is empty.
        return if text.is_empty() { 0 } else { u32::MAX };
    }
    if i != text.len() {
        return u32::MAX;
    }
    if overflow {
        return u32::MAX;
    }
    let v = value as u32;
    if negative {
        v.wrapping_neg()
    } else {
        v
    }
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
