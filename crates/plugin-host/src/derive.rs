// SPDX-License-Identifier: GPL-3.0-only
//! Game-call rows derived from what the engine already knows about each translated function
//! (#1398): no row is written by hand for a function this covers.
//!
//! Two sources, joined:
//!
//! - The translation's own signature, where it is registered: `entry!(0x005b4be0,
//!   fn_005b4be0(ScriptArgs) -> bool)`. It gives the argument words in the uniform form (`this`
//!   first; each type's width is its `Arg::WORDS`) and whether the result is a float (`ST(0)`).
//!   It does not say which words travel in registers or who removes the stack words: the uniform
//!   form leaves the x86 convention out on purpose ([`engine_core::abi`]).
//! - `data/game_fn_facts.tsv`: per function of the executable, the byte count of its own `ret N`
//!   and whether its body reads `ecx` (and `edx`) before writing it.
//!
//! The join ([`convention`]): a function that removes `4 * n` bytes takes `n` stack words, and
//! is a `thiscall` when the signature has one word more (the object), a `stdcall` when it has
//! exactly `n`, a `fastcall` when it has two more and reads both registers. A function with a
//! plain `ret` is `cdecl` with the signature's words, or, when its body reads `ecx` first, a
//! `thiscall` with no stack word (one word) or a `fastcall` (two). Anything else is not derived
//! and says why; such a function stays refused unless `data/game_calls.tsv` has a row for it.
//!
//! [`scan`] reads the workspace's sources, so it runs in the tool that writes
//! `data/game_calls_derived.tsv` (`examples/derive_game_calls.rs`) and in the test that checks
//! the written rows against the sources as they are now, never in the game.

use crate::game_calls::{Conv, Returns};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// What the signatures registered at one address say: the argument words and the result kind,
/// each `None` when a type's width or kind is not known or the registrations disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signature {
    pub words: Option<u32>,
    pub returns: Option<Returns>,
}

/// One row of `data/game_fn_facts.tsv`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fact {
    pub ret: u32,
    /// `c`, `d`, `-` or `?` (the file's header says what each means).
    pub reg: char,
}

/// A derived row: the convention, the stack words, the result kind.
pub type Derived = (Conv, u32, Returns);

/// One-word argument types of [`engine_core::abi`].
const ONE_WORD: [&str; 10] = [
    "u32", "i32", "u8", "i8", "u16", "i16", "bool", "f32", "Ptr", "Unread",
];
const TWO_WORDS: [&str; 3] = ["f64", "u64", "i64"];
/// Argument types that stand for a variable tail: the words are not a fixed count.
const VARIABLE: [&str; 3] = ["VarArgs", "FormatArguments", "FormatCall"];

/// The last path segment of a type with its generic arguments and white space taken off.
fn base(ty: &str) -> String {
    let t: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.split('<').next().unwrap_or_default();
    t.rsplit("::").next().unwrap_or_default().to_string()
}

/// Splits a parameter list at its top-level commas.
fn split(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut from) = (0i32, 0usize);
    for (i, c) in list.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(list[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(list[from..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// The text from `open` (just past an opening bracket) to its closing bracket, and what
/// follows. `->` is not a bracket.
fn bracketed(text: &str) -> Option<(&str, &str)> {
    let mut depth = 1i32;
    let bytes = text.as_bytes();
    for (i, &c) in bytes.iter().enumerate() {
        match c {
            b'(' | b'[' | b'<' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b')' | b']' | b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&text[..i], &text[i + 1..]));
                }
            }
            b';' | b'{' | b'}' => return None,
            _ => {}
        }
    }
    None
}

/// The registrations in one source text: (address, parameter types, result type).
fn entries(text: &str) -> Vec<(u32, String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("entry!(") {
        rest = &rest[at + 7..];
        let Some((inner, _)) = bracketed(rest) else {
            continue;
        };
        let Some((addr, call)) = inner.split_once(',') else {
            continue;
        };
        let addr = addr.trim().replace('_', "");
        let Some(addr) = addr
            .strip_prefix("0x")
            .and_then(|h| u32::from_str_radix(h, 16).ok())
        else {
            continue;
        };
        let Some((name, after)) = call.split_once('(') else {
            continue;
        };
        if !name
            .trim()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
        {
            continue;
        }
        let Some((params, tail)) = bracketed(after) else {
            continue;
        };
        let result = match tail.trim().strip_prefix("->") {
            Some(r) => r.trim().to_string(),
            None if tail.trim().is_empty() => String::new(),
            None => continue,
        };
        out.push((addr, params.to_string(), result));
    }
    out
}

/// The widths `impl Arg for T` declare in one source text: (type, the `WORDS` expression).
fn widths(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("Arg for ") {
        rest = &rest[at + 8..];
        let name = base(rest.split(['{', '\n']).next().unwrap_or_default());
        let Some(body) = rest.split_once('{').map(|(_, b)| b) else {
            continue;
        };
        // The constant is the impl's first item.
        let head: String = body.chars().take(400).collect();
        if let Some(expr) = head
            .split_once("const WORDS: usize =")
            .and_then(|(_, e)| e.split_once(';'))
            .map(|(e, _)| e.trim().to_string())
        {
            out.push((name, expr));
        }
    }
    out
}

/// Whether a source file is a test's (its registrations are doubles and fixtures).
fn test_file(path: &Path) -> bool {
    let p = path.to_string_lossy().replace('\\', "/");
    p.contains("/tests/")
        || p.contains("/examples/")
        || p.contains("/plugin-host/")
        || p.ends_with("_tests.rs")
        || p.ends_with("/tests.rs")
}

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// Reads every registration under `crates` (a workspace's `crates` folder): the signature at
/// each address.
pub fn scan(crates: &Path) -> BTreeMap<u32, Signature> {
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    files.sort();
    let mut found: Vec<(u32, String, String)> = Vec::new();
    let mut declared: HashMap<String, BTreeSet<String>> = HashMap::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if text.contains("Arg for ") {
            for (name, expr) in widths(&text) {
                declared.entry(name).or_default().insert(expr);
            }
        }
        if !test_file(&path) && text.contains("entry!(") {
            found.extend(entries(&text));
        }
    }
    let width = |ty: &str| -> Option<u32> {
        let b = base(ty);
        if VARIABLE.contains(&b.as_str()) {
            return None;
        }
        if ONE_WORD.contains(&b.as_str()) {
            return Some(1);
        }
        if TWO_WORDS.contains(&b.as_str()) {
            return Some(2);
        }
        let exprs = declared.get(&b)?;
        if exprs.len() != 1 {
            return None;
        }
        exprs.iter().next()?.parse().ok()
    };
    let kind = |ty: &str| -> Option<Returns> {
        match base(ty).as_str() {
            "f32" | "f64" => Some(Returns::Float),
            "" | "u32" | "i32" | "u8" | "i8" | "u16" | "i16" | "bool" | "Ptr" | "u64" | "i64" => {
                Some(Returns::Int)
            }
            _ => None,
        }
    };
    let mut out: BTreeMap<u32, Signature> = BTreeMap::new();
    for (addr, params, result) in found {
        let words = split(&params)
            .into_iter()
            .map(width)
            .try_fold(0u32, |sum, w| w.map(|w| sum + w));
        let sig = Signature {
            words,
            returns: kind(&result),
        };
        out.entry(addr)
            .and_modify(|have| {
                if have.words != sig.words {
                    have.words = None;
                }
                if have.returns != sig.returns {
                    have.returns = None;
                }
            })
            .or_insert(sig);
    }
    out
}

/// Parses `data/game_fn_facts.tsv`.
pub fn parse_facts(text: &str) -> Result<HashMap<u32, Fact>, String> {
    let mut out = HashMap::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |what: &str| format!("game_fn_facts.tsv line {}: {what}", n + 1);
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 3 {
            return Err(at("want 3 columns"));
        }
        let addr = u32::from_str_radix(f[0], 16).map_err(|_| at("address"))?;
        let ret = f[1].parse().map_err(|_| at("ret"))?;
        let reg = match f[2] {
            "c" => 'c',
            "d" => 'd',
            "-" => '-',
            "?" => '?',
            _ => return Err(at("reg")),
        };
        out.insert(addr, Fact { ret, reg });
    }
    Ok(out)
}

/// The convention of a function from its signature and its facts, or why there is none.
pub fn convention(sig: Signature, fact: Option<Fact>) -> Result<Derived, &'static str> {
    let Some(words) = sig.words else {
        return Err("the argument words are not known from the signature");
    };
    let Some(returns) = sig.returns else {
        return Err("the result's kind is not known from the signature");
    };
    let Some(fact) = fact else {
        return Err("no single ret N was read for the function");
    };
    let reads_ecx = matches!(fact.reg, 'c' | 'd');
    let n = fact.ret / 4;
    if fact.ret > 0 {
        return if words == n + 1 {
            Ok((Conv::Thiscall, n, returns))
        } else if words == n {
            if reads_ecx {
                Err("the body reads ecx and the signature has no word for it")
            } else {
                Ok((Conv::Stdcall, n, returns))
            }
        } else if words == n + 2 && fact.reg == 'd' {
            Ok((Conv::Fastcall, n, returns))
        } else {
            Err("the signature's words disagree with the function's ret N")
        };
    }
    match (words, fact.reg) {
        (0, 'c' | 'd') => Err("the body reads ecx and the signature has no word for it"),
        (0, _) => Ok((Conv::Cdecl, 0, returns)),
        (_, '-') => Ok((Conv::Cdecl, words, returns)),
        (1, 'c' | 'd') => Ok((Conv::Thiscall, 0, returns)),
        (2, 'd') => Ok((Conv::Fastcall, 0, returns)),
        (_, '?') => Err("the body's first use of ecx was not found"),
        _ => Err("the body reads ecx and takes stack words the caller removes"),
    }
}

/// Every derived row, and for the others the reason with its addresses.
pub type Outcome = (BTreeMap<u32, Derived>, BTreeMap<&'static str, Vec<u32>>);

/// [`convention`] for every scanned signature.
pub fn derive(signatures: &BTreeMap<u32, Signature>, facts: &HashMap<u32, Fact>) -> Outcome {
    let mut rows = BTreeMap::new();
    let mut not: BTreeMap<&'static str, Vec<u32>> = BTreeMap::new();
    for (&addr, &sig) in signatures {
        match convention(sig, facts.get(&addr).copied()) {
            Ok(row) => {
                rows.insert(addr, row);
            }
            Err(why) => not.entry(why).or_default().push(addr),
        }
    }
    (rows, not)
}

/// One row as `data/game_calls_derived.tsv` writes it: the address, then the convention's letter
/// (`c`decl, `s`tdcall, `t`hiscall, `f`astcall), the stack words and `f` for a float result.
pub fn line(addr: u32, (conv, words, returns): Derived) -> String {
    let letter = match conv {
        Conv::Cdecl | Conv::Varargs => 'c',
        Conv::Stdcall => 's',
        Conv::Thiscall => 't',
        Conv::Fastcall => 'f',
    };
    let float = if returns == Returns::Float { "f" } else { "" };
    format!("{addr:08x}\t{letter}{words}{float}")
}

/// Parses `data/game_calls_derived.tsv`.
pub fn parse_derived(text: &str) -> Result<BTreeMap<u32, Derived>, String> {
    let mut out = BTreeMap::new();
    for (n, l) in text.lines().enumerate() {
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let at = |what: &str| format!("game_calls_derived.tsv line {}: {what}", n + 1);
        let (addr, code) = l.split_once('\t').ok_or_else(|| at("want 2 columns"))?;
        let addr = u32::from_str_radix(addr, 16).map_err(|_| at("address"))?;
        let conv = match code.chars().next() {
            Some('c') => Conv::Cdecl,
            Some('s') => Conv::Stdcall,
            Some('t') => Conv::Thiscall,
            Some('f') => Conv::Fastcall,
            _ => return Err(at("convention")),
        };
        let (digits, returns) = match code[1..].strip_suffix('f') {
            Some(d) => (d, Returns::Float),
            None => (&code[1..], Returns::Int),
        };
        let words = digits.parse().map_err(|_| at("stack words"))?;
        out.insert(addr, (conv, words, returns));
    }
    Ok(out)
}

/// The header of `data/game_calls_derived.tsv`.
pub const HEADER: &str = "\
# The game's functions a plugin DLL may call by address, derived (nv-rs#1398): one row for every
# translated function whose signature and whose own `ret N` give its convention. Written by
# `cargo run -p plugin-host --example derive_game_calls` from the `entry!` registrations in the
# workspace and `game_fn_facts.tsv`; do not edit a row by hand: a function this gets wrong or
# cannot give gets a row in `game_calls.tsv`, which wins. A test checks every row here against
# the signatures as they are now (a changed signature: run the tool again, or delete the row).
#
# address, then: c cdecl, s stdcall, t thiscall (ecx is the first word), f fastcall (ecx, edx);
# the stack words; a trailing f when the result is a float in ST(0).
";

#[cfg(test)]
#[path = "derive_tests.rs"]
mod tests;
