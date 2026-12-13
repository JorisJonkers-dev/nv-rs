### kNVSE built in behind its own row
- Files: `crates/host/src/fork_fix_rows.rs` (`KNVSE_INSTALLED`, fork-owned), `crates/host/src/fixes.rs` (its lines in `OFF_IN_EVERY_PRESET` and `NO_ADDRESS`, its test), `crates/host/data/game_ini.tsv` and `distribution/nv-rs-sections.ini` (`bKNVSEInstalled`)
- Upstream approach: upstream has no kNVSE; a script that calls one of its commands fails to compile unless the plugin's DLL is loaded
- Fork approach: the built-in kNVSE (`crates/knvse`) answers "installed" only with the fixes row `NV_KNVSE_INSTALLED`, off in every preset until its commands are checked in the game; off, the plugin loader treats a player's `kNVSE.dll` as a plugin with no built-in counterpart, and one start line says which kNVSE the run has
- Decision: keep
- Reason: before the row nothing switched the built-in on, while the loader skipped `kNVSE.dll` as built in, so a player got neither (nv-rs#1336)
- Evidence: `fixes::tests::knvse_installed_is_off_in_every_preset_and_its_row_turns_the_built_in_on`, `fork_plugins::tests::knvse_dll_is_carried_only_while_the_built_in_answers`, `commands::tests::the_switch_puts_the_commands_in_the_table_and_without_it_none_is_found` in `crates/knvse`
