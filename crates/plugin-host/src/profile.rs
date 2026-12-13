// SPDX-License-Identifier: GPL-3.0-only
//! `GetPrivateProfileStringA`/`W` and `GetPrivateProfileIntA`/`W` (kernel32): a plugin reads its
//! settings from an INI file beside its DLL (ttw_nvse.dll stopped at the first, #1376's survey).
//! The file comes through the host's file layer ([`engine_core::mod_files`]: the mod manager's
//! view of the game folder) and is only read; the `Write` functions are not answered.
//!
//! The rules are those of Microsoft's reference for the functions:
//! - a section is `[name]`, a key `name=value`; names compare without case; blanks around a
//!   name and a value are dropped, and a value in one pair of matching quotes (`"` or `'`) loses
//!   them; a line that starts with `;` is a comment;
//! - a missing file, section or key gives the default (a null default is the empty string; its
//!   trailing blanks are dropped). A missing file sets the last error to `ERROR_FILE_NOT_FOUND`;
//! - a null key gives the section's key names, a null section the file's section names: each
//!   ended by a NUL, the list by one more;
//! - the answer is the count of characters copied without the final NUL. A buffer too small
//!   gets the first `size - 1` characters and a NUL (answer `size - 1`); for a list, the first
//!   `size - 2` and two NULs (answer `size - 2`);
//! - a file name with no path is looked for in the Windows directory, which the host does not
//!   have: it is a missing file.
//!
//! The integer forms answer the default for a missing or empty value, else the value's leading
//! decimal digits (with a sign), 0 when it has none.

use crate::crt::{rt, wr};
use crate::winapi::{wide_name, ERROR_FILE_NOT_FOUND};
use crate::x86::Stop;
use engine_core::prelude::*;

/// What a lookup found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// A key's value.
    Value(Vec<u8>),
    /// Key names of a section, or section names of the file.
    List(Vec<Vec<u8>>),
    /// No such section or key.
    Nothing,
}

fn trim(s: &[u8]) -> &[u8] {
    let blank = |c: &u8| *c == b' ' || *c == b'\t';
    let start = s.iter().position(|c| !blank(c)).unwrap_or(s.len());
    let end = s.iter().rposition(|c| !blank(c)).map_or(start, |i| i + 1);
    &s[start..end]
}

/// The file's text as bytes: UTF-16 with a byte order mark is narrowed (`?` for a character
/// outside ASCII), a UTF-8 mark is dropped.
fn text(bytes: &[u8]) -> Vec<u8> {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return rest
            .chunks_exact(2)
            .map(|c| match u16::from_le_bytes([c[0], c[1]]) {
                u @ 0..=0x7f => u as u8,
                _ => b'?',
            })
            .collect();
    }
    bytes
        .strip_prefix(&[0xef, 0xbb, 0xbf])
        .unwrap_or(bytes)
        .to_vec()
}

/// Looks `key` of `section` up in an INI file's bytes (`None`: the list form, module
/// documentation).
pub(crate) fn find(bytes: &[u8], section: Option<&[u8]>, key: Option<&[u8]>) -> Found {
    let text = text(bytes);
    let mut names = Vec::new();
    // Whether the lines read belong to the section asked for, and whether it was met at all.
    let (mut inside, mut met) = (false, false);
    for line in text.split(|&c| c == b'\n' || c == b'\r') {
        let line = trim(line);
        if line.is_empty() || line[0] == b';' {
            continue;
        }
        if line[0] == b'[' {
            let end = line.iter().position(|&c| c == b']').unwrap_or(line.len());
            let name = trim(&line[1..end]);
            match section {
                None => names.push(name.to_vec()),
                Some(s) => {
                    inside = name.eq_ignore_ascii_case(trim(s));
                    met |= inside;
                }
            }
            continue;
        }
        if !inside {
            continue;
        }
        let (name, value) = match line.iter().position(|&c| c == b'=') {
            Some(i) => (trim(&line[..i]), trim(&line[i + 1..])),
            None => (line, &[][..]),
        };
        match key {
            None => names.push(name.to_vec()),
            Some(k) if name.eq_ignore_ascii_case(trim(k)) => {
                let quoted = value.len() >= 2
                    && (value[0] == b'"' || value[0] == b'\'')
                    && value[value.len() - 1] == value[0];
                let value = if quoted {
                    &value[1..value.len() - 1]
                } else {
                    value
                };
                return Found::Value(value.to_vec());
            }
            Some(_) => {}
        }
    }
    match (section, key) {
        (None, _) => Found::List(names),
        (Some(_), None) if met => Found::List(names),
        _ => Found::Nothing,
    }
}

/// The file `name` through the host's file layer; `None` (and `ERROR_FILE_NOT_FOUND`) when it
/// is not there, is null, or has no path.
fn file(e: &mut Engine, name: Option<&[u8]>) -> Option<Vec<u8>> {
    let bytes = name
        .filter(|n| n.iter().any(|c| matches!(c, b'\\' | b'/' | b':')))
        .and_then(|n| engine_core::mod_files::read(e, n));
    if bytes.is_none() {
        rt(e).last_error = ERROR_FILE_NOT_FOUND;
    }
    bytes
}

/// The answer in characters: the value or the default, or the list with its NULs; and whether
/// it is a list.
fn answer(found: Found, default: &[u8]) -> (Vec<u8>, bool) {
    match found {
        Found::Value(v) => (v, false),
        Found::List(names) => {
            let mut all = Vec::new();
            for n in names {
                all.extend_from_slice(&n);
                all.push(0);
            }
            (all, true)
        }
        Found::Nothing => {
            let end = default
                .iter()
                .rposition(|&c| c != b' ')
                .map_or(0, |i| i + 1);
            (default[..end].to_vec(), false)
        }
    }
}

/// Writes the answer to the caller's buffer of `size` characters of `unit` bytes each and
/// answers the count copied (module documentation).
fn give(
    e: &mut Engine,
    out: u32,
    size: u32,
    unit: u32,
    (mut chars, list): (Vec<u8>, bool),
) -> Result<u32, Stop> {
    if out == 0 || size == 0 {
        return Ok(0);
    }
    // The NULs a short buffer ends with: one for a string, two for a list.
    let ends = if list { 2 } else { 1 };
    let copied = if chars.len() as u32 + 1 > size {
        let keep = size.saturating_sub(ends);
        chars.truncate(keep as usize);
        chars.resize(size as usize, 0);
        keep
    } else {
        chars.push(0);
        chars.len() as u32 - 1
    };
    let bytes: Vec<u8> = if unit == 2 {
        chars.iter().flat_map(|&c| [c, 0]).collect()
    } else {
        chars
    };
    wr(e, out, &bytes)?;
    Ok(copied)
}

/// A string argument: null is `None`.
fn narrow(e: &mut Engine, at: u32) -> Option<Vec<u8>> {
    (at != 0).then(|| e.mem.cstr(at))
}
fn wide(e: &mut Engine, at: u32) -> Result<Option<Vec<u8>>, Stop> {
    if at == 0 {
        return Ok(None);
    }
    wide_name(e, at).map(Some)
}

/// The value of `key` in `section` of `file`, or what stands for it.
fn string(
    e: &mut Engine,
    section: Option<Vec<u8>>,
    key: Option<Vec<u8>>,
    default: Option<Vec<u8>>,
    name: Option<Vec<u8>>,
) -> (Vec<u8>, bool) {
    let found = match file(e, name.as_deref()) {
        Some(bytes) => find(&bytes, section.as_deref(), key.as_deref()),
        None => Found::Nothing,
    };
    answer(found, default.as_deref().unwrap_or(b""))
}

/// `GetPrivateProfileStringA(section, key, default, out, size, file)`.
pub(crate) fn string_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let (section, key) = (narrow(e, a[0]), narrow(e, a[1]));
    let (default, name) = (narrow(e, a[2]), narrow(e, a[5]));
    let got = string(e, section, key, default, name);
    give(e, a[3], a[4], 1, got)
}

/// `GetPrivateProfileStringW`: as the narrow form, in UTF-16.
pub(crate) fn string_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let (section, key) = (wide(e, a[0])?, wide(e, a[1])?);
    let (default, name) = (wide(e, a[2])?, wide(e, a[5])?);
    let got = string(e, section, key, default, name);
    give(e, a[3], a[4], 2, got)
}

/// The integer a value stands for: its leading decimal digits with a sign, 0 without any.
fn integer(value: &[u8]) -> u32 {
    let (negative, digits) = match value.split_first() {
        Some((b'-', rest)) => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, value),
    };
    let n = digits
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .fold(0u32, |n, c| {
            n.wrapping_mul(10).wrapping_add(u32::from(c - b'0'))
        });
    if negative {
        n.wrapping_neg()
    } else {
        n
    }
}

fn int(
    e: &mut Engine,
    section: Option<Vec<u8>>,
    key: Option<Vec<u8>>,
    default: u32,
    name: Option<Vec<u8>>,
) -> u32 {
    let (Some(section), Some(key)) = (section, key) else {
        return default;
    };
    match file(e, name.as_deref()).map(|bytes| find(&bytes, Some(&section), Some(&key))) {
        Some(Found::Value(v)) if !v.is_empty() => integer(&v),
        _ => default,
    }
}

/// `GetPrivateProfileIntA(section, key, default, file)`.
pub(crate) fn int_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let (section, key, name) = (narrow(e, a[0]), narrow(e, a[1]), narrow(e, a[3]));
    Ok(int(e, section, key, a[2], name))
}

/// `GetPrivateProfileIntW`.
pub(crate) fn int_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let (section, key, name) = (wide(e, a[0])?, wide(e, a[1])?, wide(e, a[3])?);
    Ok(int(e, section, key, a[2], name))
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
