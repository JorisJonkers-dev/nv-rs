### Broken plugin lists and case twins are named in the log
- Files: `crates/engine-fallout-misc/src/fork_plugin_list.rs` (fork-owned), `crates/engine-fallout-misc/src/lib.rs`, `crates/engine-fallout-misc/src/units/fallout_misc/main_p2.rs` (`fn_00872430`), `crates/engine-platform/src/fork_platform.rs` (fork-owned, `note_case_twins`), `crates/engine-platform/src/files.rs` (`listing_of`)
- Upstream approach: `Main::LoadPluginsFromFile` (`00872430`) passes over a plugin list it cannot open and a line that matches no plugin without a word, as the game does; the listing off Windows lists two plugins or archives of one folder whose names differ only in case, without a word
- Fork approach: each case prints one line naming the file, the line or the two names and the likely cause (trailing blanks or a carriage return, a leading `*`, an extension other than `.esm`/`.esp`, a file not in Data); nothing the game does changes
- Decision: keep; offer upstream if it wants the log lines
- Reason: nv-rs#1318; the 0-byte data file line (nv-rs#1310) is the model; docs/MODS.md
- Evidence: `main_p2.rs` tests `fork_list_file_names_the_lines_that_match_no_plugin`, `fork_list_file_that_cannot_be_opened_is_named`; `fork_plugin_list::tests`; `files.rs` `fork_plugin_twins_in_one_folder_are_named_and_both_still_listed` (runs where the file system keeps case); `fork_platform::case_twin_tests`
