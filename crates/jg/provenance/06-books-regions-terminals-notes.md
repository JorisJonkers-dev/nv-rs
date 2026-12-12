# Group 6: books, regions, terminals and notes (translated from the source)

Written 2026-12-12. Source: JohnnyGuitar NVSE 5.28 at 6215c70 (LGPL-2.1; see `NOTICE`):
`JG/functions/fn_book.cpp`, `fn_region.cpp`, `fn_terminal.cpp` and the note commands of
`fn_form.cpp`; the parameter lists of `nvse/nvse/ParamInfos.h`; the class helpers of
`JG/internal/Game/Bethesda/` (`BSSimpleList.inl`, `BGSNote.cpp`, `TESObjectBOOK.cpp`,
`TESRegionData.cpp`, `TESRegionDataList.cpp`, `TESWeatherList.cpp`, `TESTexture.cpp`,
`BGSSaveLoadGame.cpp`, `BGSTerminal.cpp`) and the vtable addresses of `nvse/nvse/GameForms.h`
(`IS_TYPE` compares a form's vtable with them). Opcodes: the place of each name in the
registration list of `JG/internal/JG/JohnnyCommands.cpp` from 0x3100
(`.fork/catalogue/ref/johnnyguitar.tsv`).

Field places, checked against the engine crates: `TESObjectBOOK` data at +0xC0 (engine-fallout-forms
`tesobjectbook.rs`, `00514fd0` reads +0xC1); `TESRegion::pRegionDataList` +0x18 (engine-fallout-env
`tesregion.rs`); `TESRegionData` `bOverride` +4, `ucPriority` +6 (`tesregiondataweather.rs`);
`BGSTerminal` menu items +0x98 and `TERMINAL_MENU_ITEM` (0x78 bytes; texts +0, +8, note +0x6C,
submenu +0x70, flags +0x74) (`bgsterminal.rs`); `BGSNote` data +0x6C, speaker +0x70, quests +0x74,
type +0x7C, read +0x7D (`bgsnote.rs`).

| Command | Plugin behaviour kept | Port's answer where the plugin would crash |
|---|---|---|
| `Get/SetBookFlags`, `Get/SetBookSkill` | `IS_ID` book; skill through `GetTeaches` / `ToArrayIndex(SKILL)`; actor value 0..76 | - |
| region weather commands | `IS_TYPE` region and weather; `Find(3)`; priority 0..100; add at the head, refuse a listed weather; remove by `RemoveHead` on the node | a region without a data list: 0 |
| `GetNthRegionWeather*` | index above 0, counted from the head (1 is the second entry); `...Type` writes the id as a number | `...Global` with a chance but no global: 0 |
| `Get/SetRegionMapName` | `Find(4)`, the virtual name slots; a region without map data gets one from `ConstructRegionData(4)`, at the head | - |
| terminal item commands | `IS_TYPE` terminal; item by `GetAt`; text type 1 entry, 2 result; flags the low byte; add by the game's constructor and `AddMenuItem`; remove by `RemoveHead` and the deleting destructor | - |
| `RefreshTerminalMenu` (`rtm`) | `DisplayTerminal(false)` on the open `ComputersMenu` | - |
| note commands | getters answer only for the note type; `SetNoteSound`/`SetNoteSpeaker` unchecked; `SetNoteRead` any form, saved only with its third argument; quest list as numbers | `AddNoteQuest` etc. with no quest: 0 |

The console lines the plugin prints in console mode are printed the same way. Not run in the game
yet: the tests stand in for the game's functions named above.
