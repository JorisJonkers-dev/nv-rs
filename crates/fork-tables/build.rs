//! Merges the fork's rows into the upstream-owned tables at build time (src/merge.rs has the rule):
//! `crates/host/data/game_ini.tsv` with `crates/host/data/game_ini.d/*.tsv`, and the launcher's
//! plain texts from `crates/nv-launcher/data/plain.d/*.tsv`. A bad fragment stops the build with its
//! file and line.
use std::path::{Path, PathBuf};

#[path = "src/merge.rs"]
mod merge;

/// The files of `dir` ending in `.tsv`, sorted by name, as (path, text). Names starting with a dot
/// are not read.
fn fragments(dir: &Path) -> Vec<(String, String)> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == "tsv")
                && !p.file_name().unwrap().to_string_lossy().starts_with('.')
        })
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            println!("cargo:rerun-if-changed={}", p.display());
            let text =
                std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p.display().to_string(), text)
        })
        .collect()
}

fn borrowed(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

fn main() {
    let crates = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let table = crates.join("host/data/game_ini.tsv");
    println!("cargo:rerun-if-changed={}", table.display());
    let base =
        std::fs::read_to_string(&table).unwrap_or_else(|e| panic!("{}: {e}", table.display()));
    let frags = fragments(&crates.join("host/data/game_ini.d"));
    let merged =
        merge::merge(&base, &borrowed(&frags)).unwrap_or_else(|e| panic!("game_ini.d: {e}"));
    std::fs::write(out.join("game_ini.tsv"), merged).unwrap();

    let frags = fragments(&crates.join("nv-launcher/data/plain.d"));
    let rows = merge::plain_rows(&borrowed(&frags)).unwrap_or_else(|e| panic!("plain.d: {e}"));
    let mut rs = String::from("[\n");
    for [k, l, t] in rows {
        rs.push_str(&format!("    ({k:?}, {l:?}, {t:?}),\n"));
    }
    rs.push(']');
    std::fs::write(out.join("plain.rs"), rs).unwrap();
}
