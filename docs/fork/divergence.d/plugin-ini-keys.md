### The plugin INI files' keys: a table, and the keys the engine does not honour named in the log
- Files: `crates/nvse/src/plugin_ini.rs`, `crates/nvse/src/plugin_ini_tests.rs`, `crates/nvse/data/plugin_ini_keys.tsv`, `crates/nvse/src/lib.rs`, `crates/jip/src/game_patches/settings.rs`, `crates/knvse/src/settings.rs`, `crates/nvse/src/tick.rs`, `crates/nvse/src/saveload.rs`, `crates/johnnyguitar/src/lib.rs`
- Upstream approach: upstream reads JIP's `[GamePatches]` and says nothing about the other keys of a plugin's INI file; it has no table of them
- Fork approach: `data/plugin_ini_keys.tsv` lists every key the original plugin reads from `jip_nvse.ini`, `kNVSE.ini`, `JohnnyGuitar.ini` and `nvse_config.ini` with what the engine does with it (honoured, moot, ignored) and why; when the extender reads its file (for the last two, which no reader of the engine reads: at JohnnyGuitar's deferred start and xNVSE's first frame), each key in it the engine does not honour (or does not know) is named once in the port's log (#508). The other plugin INI files of the issue are not in the table yet
- Decision: keep
- Reason: a mod's settings that do nothing in the engine are named, never silently dropped (#508)
- Evidence: the `plugin_ini` tests in `crates/nvse`; the table checks in `crates/jip` and `crates/knvse`
