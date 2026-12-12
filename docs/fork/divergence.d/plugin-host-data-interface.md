### The plugin data interface's functions in xNVSE's decompiler
- Files: `crates/nvse/src/decompile.rs`, `crates/nvse/src/decompile_tests.rs`, `crates/plugin-host/src/interfaces.rs`
- Upstream approach: upstream has no plugin host; the decompiler gives a whole script's text and whether a script calls a command, not one analyzer line
- Fork approach: `decompile::analyzer_line` gives one line's text as xNVSE's `PluginDecompileScript` copies it (`analyzer.lines.at(n)->ToString()`); the plugin host's data interface hands it out with the other `GetFunc` functions
- Decision: keep
- Reason: a loaded plugin DLL that asks the data interface for `DecompileScript` gets xNVSE's function instead of 0
- Evidence: `one_analyzer_line_without_its_indent` in `crates/nvse` and the data interface tests in `crates/plugin-host`
