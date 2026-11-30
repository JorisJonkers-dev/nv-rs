### Upstream tests that fail on upstream's own main
- Files: `crates/engine/tests/typed_interface.rs`
- Upstream approach: `no_family_past_its_gate_holds_an_overridable_address` lists the overridable addresses a family on by default may hold because only a plugin or a script or frame function overrides them; upstream's `game_update` family (slaterain/nv-rs#1265) types `00455490`, a script or frame function in `overridable.tsv`, without adding it, so the test fails on upstream's main at `66660ef1`
- Fork approach: `("game_update", 0x0045_5490)` joins that list, as the scripts family's script or frame functions are; the test's checks are unchanged
- Decision: keep; drop when upstream adds the row
- Reason: the test's intent covers the address (the family goes by address only while the overriding function runs); the fork's CI runs typed_interface
- Evidence: the typed interface 2/3 job of the sync to `66660ef1` failed with `[("game_update", 455490, "script or frame function")]`
