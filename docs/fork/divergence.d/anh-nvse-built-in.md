### AnhNVSE's commands built in
- Files: `Cargo.toml` (member), `crates/host/Cargo.toml`, `crates/host/src/lib.rs` (`anh_nvse::install`), `crates/anh-nvse` (new)
- Upstream approach: upstream has no AnhNVSE; a script compiled with its opcodes fails at that line unless the plugin's DLL is loaded
- Fork approach: all 46 AnhNVSE 1.3.0 commands (`0x3600` to `0x362D`) are registered at their opcodes, translated from the plugin's GPL-3.0 source (`anhatthezoo/AnhNVSE` at b9d79b2), and the plugin is listed with xNVSE as "AnhNVSE" version 130, so `IsPluginInstalled` and `GetPluginVersion` answer as with the DLL
- Decision: keep
- Reason: Main And Pause Menus Overhaul calls `GetQuestCompletedAlt` 66 times and `Sv_PadStart` for its clock and date; other mods check for the plugin before they call its math, string and zone commands. AnhNVSE's DLL stops in the plugin host before it registers a command (nv-rs#511)
- Evidence: the record and command tests in `crates/anh-nvse`
