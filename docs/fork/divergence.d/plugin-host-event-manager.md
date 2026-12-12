### The plugin interface's remaining slots in xNVSE's code
- Files: `crates/nvse/src/events.rs`, `crates/nvse/src/event_commands.rs`, `crates/nvse/src/events_tests.rs`, `crates/nvse/src/commands/string.rs`, `crates/nvse/src/saveload.rs`, `crates/plugin-host/src/interfaces.rs`
- Upstream approach: upstream has no plugin host; its event manager keeps script handlers only, and the co-save path, the format-string reader's trailing parameters and the decompiler are not offered to plugins
- Fork approach: the event manager keeps plugin (native) handlers beside the scripts' (`Callback::native`, equal by function), registers plugin events, and hands each handler's result to a plugin's result callback and the outcome to its post-dispatch callback, through calls the plugin host gives it (`set_plugin_calls`); the priority queries also pass over handlers by plugin and handler name. `saveload` keeps the last co-save path; `Formatted::trailing` is public
- Decision: keep
- Reason: every slot of xNVSE's plugin interface answers, so a loaded plugin DLL that registers events or handlers, or asks for its co-save path, runs instead of stopping at that call
- Evidence: the event-manager and interface tests in `crates/plugin-host` and `native_handlers_sit_among_the_scripts` in `crates/nvse`
