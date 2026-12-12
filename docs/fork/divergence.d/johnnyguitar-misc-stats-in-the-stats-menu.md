### JohnnyGuitar's misc stats as rows of the fork's Stats menu
- Files: `crates/johnnyguitar/src/systems/misc_stats.rs` (`install_stat_rows`) and `misc_stats_tests.rs` (fork-owned)
- Upstream approach: slaterain/nv-rs#1464 counts and saves the extra misc stats but does not show them: JohnnyGuitar's own Pip-Boy list (`UpdateMiscStatList`, the callback replaced at `0x7DDAB1`) is not built there
- Fork approach: the fork's Stats menu (`add_extra_misc_stat_rows` in `crates/engine-fallout-interface`, nv-rs#307, its address kept on the translation in `crates/engine-typed/src/kept.rs`) asks three natives for the rows after the game's own; the fork's earlier `crates/jg` registered them, and `crates/johnnyguitar` now does, from the stats made, in name order
- Decision: keep until JohnnyGuitar's own list is translated; then the natives and the menu's fork rows go together
- Reason: without it the stats a mod counts (Tale of Two Wastelands' among them) vanish from the Pip-Boy when `crates/jg` is replaced
- Evidence: `systems::misc_stats::tests::the_stats_menu_rows_are_the_stats_made`; `statsmenu.rs`'s `an_extenders_misc_stat_rows_follow_the_games_rows`
