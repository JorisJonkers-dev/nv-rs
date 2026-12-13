// SPDX-License-Identifier: GPL-3.0-only
//! `derive_game_calls [--check]`: writes `data/game_calls_derived.tsv` from the workspace's
//! `entry!` registrations and `data/game_fn_facts.tsv` ([`plugin_host::derive`]), and prints the
//! coverage: how many translated functions a plugin may call, and for the others why not.
//! `--check` writes nothing and prints the same. `--why ADDRESS...` says what is known about
//! those addresses.

use plugin_host::derive;
use std::path::Path;

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let facts = std::fs::read_to_string(here.join("data/game_fn_facts.tsv")).expect("facts");
    let facts = derive::parse_facts(&facts).expect("facts parse");
    let signatures = derive::scan(here.parent().expect("the crates folder"));
    let (rows, not) = derive::derive(&signatures, &facts);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--why") {
        for a in &args[1..] {
            let addr = u32::from_str_radix(a.trim_start_matches("0x"), 16).expect("address");
            println!(
                "{addr:08x}: signature {:?}, facts {:?}, row {:?}",
                signatures.get(&addr),
                facts.get(&addr),
                signatures
                    .get(&addr)
                    .map(|s| derive::convention(*s, facts.get(&addr).copied()))
            );
        }
        return;
    }
    println!(
        "{} addresses with a registered signature, {} derived",
        signatures.len(),
        rows.len()
    );
    for (why, addrs) in &not {
        let some: Vec<String> = addrs.iter().take(4).map(|a| format!("{a:08x}")).collect();
        println!(
            "  {:5} not derived: {why} ({}, ...)",
            addrs.len(),
            some.join(", ")
        );
    }
    if args.iter().any(|a| a == "--check") {
        return;
    }
    let mut text = String::from(derive::HEADER);
    for (&addr, &row) in &rows {
        text.push_str(&derive::line(addr, row));
        text.push('\n');
    }
    std::fs::write(here.join("data/game_calls_derived.tsv"), text).expect("write");
}
