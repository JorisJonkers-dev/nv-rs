// SPDX-License-Identifier: GPL-3.0-only
//! The derivation of game-call rows: the join on made-up signatures and facts, the reader of
//! registrations on made-up source text, and the shipped rows against the workspace as it is.

use super::*;
use crate::game_calls;

fn sig(words: u32, returns: Returns) -> Signature {
    Signature {
        words: Some(words),
        returns: Some(returns),
    }
}

fn fact(ret: u32, reg: char) -> Option<Fact> {
    Some(Fact { ret, reg })
}

#[test]
fn the_convention_follows_from_the_words_and_the_functions_own_ret() {
    use Returns::{Float, Int};
    // `ret 8` with three words: the object and two stack words.
    assert_eq!(
        convention(sig(3, Int), fact(8, 'c')),
        Ok((Conv::Thiscall, 2, Int))
    );
    // The same when the body never reads the object: the signature has the word, so it is given.
    assert_eq!(
        convention(sig(3, Int), fact(8, '-')),
        Ok((Conv::Thiscall, 2, Int))
    );
    // `ret 8` with two words: both on the stack.
    assert_eq!(
        convention(sig(2, Float), fact(8, '-')),
        Ok((Conv::Stdcall, 2, Float))
    );
    // `ret 4` with three words and both registers read.
    assert_eq!(
        convention(sig(3, Int), fact(4, 'd')),
        Ok((Conv::Fastcall, 1, Int))
    );
    // A plain `ret`: the caller removes the words, unless the one word is the object in ecx.
    assert_eq!(
        convention(sig(8, Int), fact(0, '-')),
        Ok((Conv::Cdecl, 8, Int))
    );
    assert_eq!(
        convention(sig(0, Float), fact(0, '-')),
        Ok((Conv::Cdecl, 0, Float))
    );
    assert_eq!(
        convention(sig(1, Float), fact(0, 'c')),
        Ok((Conv::Thiscall, 0, Float))
    );
    assert_eq!(
        convention(sig(2, Int), fact(0, 'd')),
        Ok((Conv::Fastcall, 0, Int))
    );
}

#[test]
fn a_function_the_data_does_not_settle_is_not_derived_and_says_why() {
    use Returns::Int;
    let no_words = Signature {
        words: None,
        returns: Some(Int),
    };
    let no_kind = Signature {
        words: Some(1),
        returns: None,
    };
    for (sig, fact, why) in [
        (no_words, fact(0, '-'), "argument words are not known"),
        (no_kind, fact(0, '-'), "result's kind is not known"),
        (sig(1, Int), None, "no single ret N"),
        (
            sig(2, Int),
            fact(8, 'c'),
            "reads ecx and the signature has no word",
        ),
        (
            sig(0, Int),
            fact(0, 'c'),
            "reads ecx and the signature has no word",
        ),
        (
            sig(5, Int),
            fact(8, 'c'),
            "disagree with the function's ret N",
        ),
        (sig(1, Int), fact(0, '?'), "first use of ecx was not found"),
        (
            sig(3, Int),
            fact(0, 'c'),
            "takes stack words the caller removes",
        ),
    ] {
        let got = convention(sig, fact).expect_err("not derived");
        assert!(got.contains(why), "{got}");
    }
}

#[test]
fn registrations_are_read_with_their_widths_and_result_kinds() {
    let dir = std::env::temp_dir().join(format!("nv-derive-test-{}", std::process::id()));
    let src = dir.join("crates/some-engine/src");
    std::fs::create_dir_all(src.join("tests")).expect("folder");
    std::fs::write(
        src.join("unit.rs"),
        "impl Arg for ScriptArgs {\n    const WORDS: usize = 8;\n}\n\
         impl<const N: usize> Arg for Many<N> {\n    const WORDS: usize = N;\n}\n\
         pub fn entries() -> Vec<(u32, AbiFn)> { vec![\n\
           entry!(0x0040_1000, a::b::first(Ptr<Thing>, f32, f64) -> f32),\n\
           entry!(0x00401010, second(ScriptArgs) -> bool),\n\
           entry!(\n    0x00401020,\n    third(\n        Ptr<\n            Long,\n        >,\n    )\n),\n\
           entry!(0x00401030, fourth(Many<3>)),\n\
           entry!(0x00401040, fifth(u32) -> Odd),\n\
           entry!(0x00401050, sixth(u32)),\n\
         ] }\n",
    )
    .expect("write");
    // The same address registered again with another parameter list, and a test's double.
    std::fs::write(
        src.join("other.rs"),
        "entry!(0x00401050, sixth(u32, u32)),\n",
    )
    .expect("write");
    std::fs::write(src.join("tests/t.rs"), "entry!(0x00401010, double(u32)),\n").expect("write");
    let got = scan(&dir.join("crates"));
    let _ = std::fs::remove_dir_all(&dir);
    let want = |w: Option<u32>, r: Option<Returns>| Signature {
        words: w,
        returns: r,
    };
    assert_eq!(
        got.into_iter().collect::<Vec<_>>(),
        vec![
            (0x0040_1000, want(Some(4), Some(Returns::Float))),
            (0x0040_1010, want(Some(8), Some(Returns::Int))),
            (0x0040_1020, want(Some(1), Some(Returns::Int))),
            (0x0040_1030, want(None, Some(Returns::Int))),
            (0x0040_1040, want(Some(1), None)),
            (0x0040_1050, want(None, Some(Returns::Int))),
        ]
    );
}

#[test]
fn a_row_is_written_and_read_back_the_same() {
    for row in [
        (Conv::Cdecl, 8, Returns::Int),
        (Conv::Thiscall, 0, Returns::Float),
        (Conv::Stdcall, 12, Returns::Int),
        (Conv::Fastcall, 1, Returns::Float),
    ] {
        let text = line(0x005b_4be0, row);
        assert_eq!(
            parse_derived(&text).expect("parses")[&0x005b_4be0],
            row,
            "{text}"
        );
    }
    assert!(parse_derived("005b4be0\tx1").is_err());
    assert!(parse_derived("005b4be0 c1").is_err());
}

fn shipped() -> BTreeMap<u32, Derived> {
    parse_derived(game_calls::DERIVED).expect("data/game_calls_derived.tsv parses")
}

/// The guard between the two tables (#1398): a row written by hand for a function the derived
/// table also has must be a known override with its reason here. Agreeing rows are dead weight
/// and are deleted; a disagreement is settled (the header of `game_calls.tsv` lists the ten of
/// the first derivation, each settled for the derived row), never left standing.
#[test]
fn no_hand_row_stands_against_a_derived_row() {
    /// (address, why the hand row wins).
    const OVERRIDES: [(u32, &str); 0] = [];
    let derived = shipped();
    let hand = game_calls::parse(include_str!("../data/game_calls.tsv")).expect("parses");
    let mut wrong = Vec::new();
    for h in &hand {
        let Some(&(conv, words, returns)) = derived.get(&h.addr) else {
            continue;
        };
        if OVERRIDES.iter().any(|(a, _)| *a == h.addr) {
            continue;
        }
        let same = (h.conv, h.stack_words, h.returns) == (conv, words, returns);
        wrong.push(format!(
            "{:08x}: by hand {:?} {} {:?}, derived {conv:?} {words} {returns:?} ({})",
            h.addr,
            h.conv,
            h.stack_words,
            h.returns,
            if same {
                "the same: delete the hand row"
            } else {
                "they disagree: settle it"
            }
        ));
    }
    assert_eq!(wrong, Vec::<String>::new());
    assert!(hand.len() < 20, "{} rows by hand", hand.len());
}

/// The rows the in-game passes found by hand, one stop at a time (#1393, #1398, #1392's rest):
/// each is in the derived table as the pass's trial row had it, and the functions those passes
/// named without a trial row are there too.
#[test]
fn the_functions_the_in_game_passes_stopped_at_are_derived() {
    use Conv::{Cdecl, Thiscall};
    use Returns::{Float, Int};
    let table = game_calls::table();
    for (addr, conv, words, returns) in [
        // ShowOffNVSE.dll (#1398)
        (0x0071_6440u32, Cdecl, 0u32, Float),
        (0x009c_8cc0, Thiscall, 0, Float),
        (0x0066_eac0, Cdecl, 1, Int),
        (0x0077_f500, Thiscall, 0, Int),
        (0x0094_c490, Thiscall, 1, Float),
        (0x008a_0c20, Thiscall, 0, Float),
        (0x0087_d670, Thiscall, 0, Int),
        (0x0093_acb0, Thiscall, 1, Float),
        (0x0095_26b0, Cdecl, 0, Int),
        (0x0096_6a20, Thiscall, 0, Float),
        (0x0093_ad30, Thiscall, 1, Int),
        (0x008a_e4c0, Thiscall, 0, Int),
        // kNVSE.dll (#1392)
        (0x0060_2150, Thiscall, 0, Int),
        (0x00a5_0f60, Thiscall, 3, Int),
        (0x008d_81e0, Thiscall, 0, Int),
        (0x0091_85e0, Thiscall, 0, Int),
        // Alpha Fixes.dll (#1393)
        (0x00b9_7ff0, Cdecl, 3, Int),
        (0x006c_6a60, Thiscall, 1, Int),
        (0x0084_4a70, Thiscall, 0, Int),
        (0x0086_3840, Thiscall, 3, Int),
        // The four of pass 6 and the first row of all (#1352), now derived.
        (0x004a_4020, Thiscall, 0, Int),
        (0x005b_4be0, Cdecl, 8, Int),
        (0x0063_4110, Thiscall, 2, Int),
        (0x00b9_7fa0, Cdecl, 2, Int),
        (0x0040_c150, Thiscall, 2, Int),
    ] {
        let row = table
            .get(&addr)
            .unwrap_or_else(|| panic!("{addr:08x} has no row"));
        assert_eq!(
            (row.conv, row.stack_words, row.returns),
            (conv, words, returns),
            "{addr:08x}"
        );
    }
}

/// Every shipped derived row is what the workspace's registrations and the facts give now: a
/// translation whose signature changed since the table was written makes its row stale, and a
/// stale row hands a function the wrong words. Functions translated since are not rows yet
/// (they stay refused until the tool runs again); that is not a failure.
#[test]
fn every_derived_row_agrees_with_the_signatures_as_they_are_now() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let facts = parse_facts(include_str!("../data/game_fn_facts.tsv")).expect("facts parse");
    let signatures = scan(here.parent().expect("the crates folder"));
    assert!(
        signatures.len() > 40_000,
        "{} signatures read",
        signatures.len()
    );
    let (now, _) = derive(&signatures, &facts);
    let rows = shipped();
    assert!(rows.len() > 40_000, "{} rows", rows.len());
    let stale: Vec<String> = rows
        .iter()
        .filter(|(addr, row)| now.get(addr) != Some(row))
        .map(|(addr, row)| format!("{addr:08x}: row {row:?}, now {:?}", now.get(addr)))
        .collect();
    assert!(
        stale.is_empty(),
        "{} stale row(s) in data/game_calls_derived.tsv; run `cargo run -p plugin-host --example \
         derive_game_calls` (or delete the rows): {:?}",
        stale.len(),
        &stale[..stale.len().min(20)]
    );
    // Every row is a function the facts know, and removes what its convention says.
    let rows: Vec<game_calls::GameCall> = rows
        .keys()
        .map(|a| game_calls::table()[a].clone())
        .collect();
    assert_eq!(game_calls::check(&rows), Vec::<String>::new());
}
