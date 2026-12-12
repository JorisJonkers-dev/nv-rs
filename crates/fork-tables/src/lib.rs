//! Fork-owned rows of upstream-owned tables, kept in fork-owned folders next to each table so the
//! fork's rows and upstream's never meet in one file (docs/fork/DIVERGENCE.md, "Fork rows of
//! upstream tables"; AGENTS.md, "Where new entries go"). The build script merges them; each upstream
//! reader takes the merged text here through one hook line.

pub mod merge;

/// `crates/host/data/game_ini.tsv` with the rows of `crates/host/data/game_ini.d/*.tsv` merged in
/// ([`merge::merge`]): what the host, the launcher, the profiles and `scripts/game-ini-sections.sh`
/// read.
pub const GAME_INI: &str = include_str!(concat!(env!("OUT_DIR"), "/game_ini.tsv"));

/// The launcher's plain names and texts (key, label, text) of `crates/nv-launcher/data/plain.d/*.tsv`:
/// they come before the launcher's own table, so a row here wins for its key.
pub const PLAIN: &[(&str, &str, &str)] = &include!(concat!(env!("OUT_DIR"), "/plain.rs"));

/// `fork` followed by `main`, as one array (`N` is both lengths together).
pub const fn plain_with<const M: usize, const N: usize>(
    main: [(&'static str, &'static str, &'static str); M],
) -> [(&'static str, &'static str, &'static str); N] {
    assert!(
        N == M + PLAIN.len(),
        "the length is the launcher's rows and the fork's"
    );
    let mut out = [("", "", ""); N];
    let mut i = 0;
    while i < PLAIN.len() {
        out[i] = PLAIN[i];
        i += 1;
    }
    while i < N {
        out[i] = main[i - PLAIN.len()];
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::merge::merge;
    use std::path::Path;

    fn fixture(name: &str) -> String {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fork/tests/fixtures/tables");
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    /// The case `scripts/fork/tests/test_move_entries.py` checks too: one rule in Rust and Python.
    #[test]
    fn the_shared_fixture_merges_to_its_expected_table() {
        let frags = [("a.tsv", fixture("a.tsv")), ("b.tsv", fixture("b.tsv"))];
        let frags: Vec<(&str, &str)> = frags.iter().map(|(n, t)| (*n, t.as_str())).collect();
        assert_eq!(
            merge(&fixture("base.tsv"), &frags).unwrap(),
            fixture("expected.tsv")
        );
    }

    #[test]
    fn a_replacing_row_keeps_its_place_and_a_new_row_follows_its_anchor() {
        let base = "# note\ns\ta\t1\ns\tb\t2\n";
        let frag = "s\tb\t9\n#after\ta\ns\tn\t3\ns\tm\t4\n";
        assert_eq!(
            merge(base, &[("f", frag)]).unwrap(),
            "# note\ns\ta\t1\ns\tn\t3\ns\tm\t4\ns\tb\t9\n"
        );
    }

    #[test]
    fn two_fragments_after_one_row_keep_their_files_order() {
        let base = "s\ta\t1\ns\tb\t2\n";
        let out = merge(
            base,
            &[("x", "#after\ta\ns\tx\t1\n"), ("y", "#after\ta\ns\ty\t1\n")],
        );
        assert_eq!(out.unwrap(), "s\ta\t1\ns\tx\t1\ns\ty\t1\ns\tb\t2\n");
    }

    #[test]
    fn an_anchor_from_a_later_fragment_waits_for_it() {
        let base = "s\ta\t1\n";
        let out = merge(
            base,
            &[("x", "#after\ty\ns\tx\t1\n"), ("y", "#after\ta\ns\ty\t1\n")],
        );
        assert_eq!(out.unwrap(), "s\ta\t1\ns\ty\t1\ns\tx\t1\n");
    }

    #[test]
    fn a_new_row_without_an_anchor_or_with_a_missing_one_is_refused() {
        assert!(merge("s\ta\t1\n", &[("f", "s\tn\t1\n")])
            .unwrap_err()
            .contains("f: the new row n"));
        assert!(merge("s\ta\t1\n", &[("f", "#after\tq\ns\tn\t1\n")])
            .unwrap_err()
            .contains("f (after q)"));
    }

    #[test]
    fn the_plain_rows_come_first() {
        let main = [("k", "main", "t.")];
        let all: [(&str, &str, &str); 1 + super::PLAIN.len()] = super::plain_with(main);
        assert_eq!(all[super::PLAIN.len()], main[0]);
        assert_eq!(&all[..super::PLAIN.len()], super::PLAIN);
    }
}
