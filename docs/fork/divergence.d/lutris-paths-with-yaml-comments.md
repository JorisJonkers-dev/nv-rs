### Lutris paths with YAML comments
- Files: `crates/game-folders/src/lib.rs` (`yaml_values`), `crates/game-folders/src/tests.rs`
- Upstream approach: upstream main's `yaml_values` keeps a trailing `# comment` as part of a plain value, so a Lutris game file whose `game_path` carries one names a folder that does not exist, and the game is not found. Checked in upstream main 0b057a66
- Fork approach: the change of the branch `fix/lutris-yaml-path-comments` of Bipboop-beep/nv-rs (commit ba9b61d0, never offered upstream): a `#` after a space or tab ends a plain value, a `#` inside a word stays, quoted values are unchanged, and a key line that holds only a comment takes the next deeper line
- Decision: keep; drop when upstream reads YAML comments itself
- Reason: Linux players who keep the game in Lutris, where a hand-edited game file may carry a comment
- Evidence: `tests::lutris_paths_with_yaml_comments_are_found`, `tests::yaml_comments_end_plain_paths_and_preserve_literal_hashes`
