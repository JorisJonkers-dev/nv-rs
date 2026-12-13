### A game call into a plugin DLL's function runs in the plugin host
- Files: `crates/engine-core/src/engine.rs` (`call_full`), `crates/engine-core/src/lib.rs` (`pub mod foreign_code;`), fork-only `crates/engine-core/src/foreign_code.rs`
- Upstream approach: no plugin DLL loads (ADR-0016); a call to an address with no translation stops the run as an untranslated function.
- Fork approach: before that stop, `call_full` asks the entry `foreign_code::install` set (the plugin host's). An address inside a mapped plugin image runs as that plugin's code in the interpreter (`thiscall`: `this` in `ecx`, the rest on the stack; on the main thread, a call from another game thread is handed to it: `plugin-code-off-the-main-thread`); any other address is declined and stops as before. kNVSE writes its own functions into game vtables, so the game's virtual call at `00a59c60` reached `2019a020` inside kNVSE.dll and stopped in frame 0 (nv-rs#1361).
- Decision: keep
- Reason: the plugin host (ADR-0018) needs a route from translated game code into plugin code; without the setting no plugin is mapped and the entry declines every address, so the path is unchanged
- Evidence: `an_untranslated_address_goes_to_the_entry_before_the_stop` (engine-core), `a_game_virtual_call_into_a_plugin_function_runs_it` (plugin-host)
