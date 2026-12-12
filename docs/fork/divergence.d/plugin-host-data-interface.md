### The plugin data interface's functions in xNVSE's decompiler
- Files: `crates/nvse/src/decompile.rs`, `crates/nvse/src/decompile_tests.rs`, `crates/nvse/src/plugins.rs`, `crates/nvse/src/vars.rs`, `crates/nvse/src/functions.rs`, `crates/plugin-host/src/interfaces.rs`, `crates/plugin-host/src/lib.rs`
- Upstream approach: upstream has no plugin host and sends plugins no `EventListDestroyed` or `PostQueryPlugins`; the decompiler gives a whole script's text and whether a script calls a command, not one analyzer line
- Fork approach: `decompile::analyzer_line` gives one line's text as xNVSE's `PluginDecompileScript` copies it (`analyzer.lines.at(n)->ToString()`); the plugin host's data interface hands it out with the other `GetFunc` functions. The event list wrap sends `kMessage_EventListDestroyed` as xNVSE's hook and `DeleteEventList` do (twice from the game's destructor, once from xNVSE's own deletes), and the plugin host sends `kMessage_PostQueryPlugins` between its query and load passes
- Decision: keep
- Reason: a loaded plugin DLL that asks the data interface for `DecompileScript` gets xNVSE's function instead of 0
- Evidence: `one_analyzer_line_without_its_indent` and `a_destroyed_event_list_is_told_to_the_plugins` in `crates/nvse` and the data interface tests in `crates/plugin-host`
