### The script extender

The built-in xNVSE (ADR-0016) is the same in both presets, except for these rows and the
differences listed first below. Like xNVSE, it
writes a `.nvse` co-save beside every save, an empty one too, in both presets: a save without
one loads as a new game for the extender without resetting what the game before held
(`Serialization.cpp`, `HandleLoadGame`), which only a save made without the extender (a vanilla
save) should get.

- **Which xNVSE it is, and its plugins.** The built-in matches xNVSE 6.4.9: `GetNVSEVersion`
  answers 6, `GetNVSERevision` 4 and `GetNVSEBeta` 9 (xNVSE's `nvse_version.h`:
  `NVSE_VERSION_INTEGER`, `NVSE_VERSION_INTEGER_MINOR`, `NVSE_VERSION_INTEGER_BETA`), and the
  co-save header says 6.4. All of them read one constant, `nvse::VERSION`
  (`crates/nvse/src/lib.rs`): change it there when the built-in catches up with a newer release.
  `IsPluginInstalled` and `GetPluginVersion` answer by what nv-rs builds in and reports as
  installed (`reported_installed` of the extenders that have one in `.fork/capabilities.json`); a name that is
  not reported answers not installed (0, and -1 for the version: xNVSE's answers for a plugin it
  did not load). No plugin DLL loads unless `NV_PLUGIN_DLLS` is on, which is off by default
  (`docs/fork/adr/0018-plugin-dlls-loaded.md`, which supersedes ADR-0016's rule that no plugin DLL
  ever loads). While JIP LN NVSE answers installed, its own versions of these two commands
  (`crates/jip/src/identity.rs`) take xNVSE's place and also answer for its names.
- **Where the port differs from xNVSE in both presets** (none is a row). `FireChallenge` with a challenge type
  outside 0 to 13: the game's function returns nothing and, for such a type, leaves its stack
  cookie in the upper bytes of the register xNVSE reads its answer from (`005F5970`), so xNVSE
  answers a number that changes from run to run and is not 0 in practically every run; the port
  answers the translated function's 0. A mod's `if FireChallenge <bad type> ...` is therefore true
  in the real game and false here. (For a type of 0 to 13 both answer 1.) `AddAnimation` and
  `DelAnimation` with a name of 256 bytes or more, and `GetNumericGameSetting`,
  `SetNumericGameSetting`, `GetNumericIniSetting`, `SetNumericIniSetting` and `GetModIndex` with
  one of 512 bytes or more, in the vanilla preset: see "Script list and scan guard" below.
  `AddSpellNS` silences the game's `QueueUIMessage` while AddSpell runs as xNVSE does (a `ret`
  written at its entry, here a wrap), and the silenced call answers 0, the function's own answer,
  where xNVSE's `ret` leaves the caller's register as it was; no translated caller reads it.
  A format string of 16 KB or more (`MessageEx`, `sv_Construct` and every command taking one,
  the text given or a `$` variable's): xNVSE copies it into its 16 KB buffers without a bound
  (`s_tempStrArgBuffer`, then `ExtractFormattedString`'s `fmtBuffer` on its stack) and writes
  past them; the port takes it whole, and cuts the formatted text at 16 KB less 3 bytes only
  where the C runtime formats it (a format with specifiers).
- **Co-save keeps other plugins** (the row above): the maintainer's decision, 2026-11-08. The
  sections are kept byte for byte from the co-save of the game loaded (none after a new game or a
  save without a co-save) and written after xNVSE's own section, with that co-save's file list:
  only while today's files are the same ones in the same order. Their data holds mod indexes of
  that list (JIP LN NVSE maps them through the list it was saved with), so under another list
  they go, as with xNVSE. JIP LN NVSE's own section is JIP's once it is built in (step 3.2):
  read into JIP's data at the load and written from it, its forms mapped to today's files.
- **JIP co-save fixes** (the row above): JohnnyGuitar NVSE 5.28's `SerializationFixes`
  (`JG/internal/JIP/JIPFixes.cpp`), which patch the shipped JIP 57.30 at its version checks, its
  size count and its skip; checked in the DLL (`jip_nvse.dll` at `10015B33`, `10016761`,
  `100167EA` and `100156BA`). VNV installs JohnnyGuitar, so on by default its players' co-saves
  load and save as they do there.
- **JIP vanilla commands** (the row above): JIP LN NVSE 57.30's `InitCmdPatches`
  (`internal/patches_cmd.h`), which writes its own handlers into seven of the game's records. Against
  the game's own: `MenuMode` adds JIP's modes 0 to 4 (not in game mode, the Pip-Boy up, a menu in the
  stack, the console open, the loading screens) and prints `MenuMode %d >> %d` in the console;
  `GetItemCount` counts from the base container and the reference's changes the way JIP does, and
  sums a form list's forms; `GetContainer` also answers an inventory reference's container;
  `IsInList` takes a temporary actor by its leveled base form; `GetHitLocation` reads the place in
  the hit data where JIP's `CopyHitDataHook` (step 3.5) writes the location (until that hook exists
  the word there is the game's own, `HitData::iRefCount`); `HasPerk` counts a follower's perks on
  followers (the player's rank, as for teammates); `0x127D` (the game's `ClearTrackedCells`, which
  does nothing) becomes `GetNVSEVersionFull`. All inert until JIP answers "installed" (step 3.10);
  off, and before that, the game's own.
- **JIP game patches** (the row above): JIP LN NVSE 57.30's always-on game patches and its
  `[GamePatches]` switches (`internal/patches_game.h`, `InitGamePatches` and `SetOptionalPatch`),
  ADR-0016 §5's fix rows; the list of what is built is in "JIP LN NVSE's game patches" below. All
  inert until JIP answers "installed" (step 3.10); off, and before that, the game's own.
- **Where a mod's files are kept** (no row: always so, the maintainer's rule of 2026-11-16): the
  INI files JIP LN's commands write (`SetINIFloat`, `SetINIString`, `SetINISection`,
  `RemoveINIKey`, `RemoveINISection`; `Data\Config\<name>.ini`), and the files of
  `WriteArrayToFile`, `WriteStringToFile`, `ModLogPrint` (`Mod Logs\<plugin>.log`) and
  `GetStringHash`'s split mode (`GetStringHash.txt`) go to the port's own folder for
  mods' files beside the saves (`nv-rs mod files`, or `NV_MOD_FILES_OUT`; docs/PLAYTESTING.md),
  never into the game's folder; reads (`GetINI*`, `FileExists`) look there first, then in the
  game's Data. A `..` that stays inside the game's folder is followed (`..\NVSE\Plugins\x.ini`
  from `Data\Config` is Data's). A name that would leave the game's folder (a `..` past it, a
  drive, another full path) is refused, where JIP would write anywhere: it reads as a missing file
  and is never written (no value, result 0). A UTF-16 settings file is read and kept as UTF-16, as
  Windows does; a file Windows' encoding guess decides (UTF-16 without its mark, big-endian) is
  read but never written. Also refused (so one file never has two names, and no mod file is
  taken for the port's own temporary `.part` file): a name part ending in a dot or a space (read
  as missing, never written), and in writes a name ending in `.part`. A name with a non-English
  letter (an accented or Cyrillic plugin or INI name) is written to the port's folder only, so
  the disk answers every spelling of it as Windows does; with no port folder set (settings kept
  for the session only) such a write is refused. Appends (`ModLogPrint`, the append flags) write only the new line, as
  JIP does, and `ReadStringFromFile` reads only the 0x3FFF bytes it uses, so a long log costs
  nothing more each frame.
- **Script error loop guard** (the row above): the maintainer's decision, 2026-11-08 (review of
  #329). One error reaches the handlers once; the console still shows every error. Kept per game
  thread: an error another thread raises meanwhile is its own and reaches the handlers.
- **Image-space event form check** (the row above): from the review of #340, 2026-11-08. Vanilla
  keeps xNVSE's read and only refuses a word that is no readable form, since ordinary play must
  not stop.
- **Script reference checks** (the row above, once "Inventory reference checks"): from the review
  of #349, 2026-11-08: `RemoveMeIR`'s freed data, OnSell's kept item and `GetInventoryItems`' base
  entry without a form, all xNVSE 6.4.9's own (`InventoryReference.cpp`'s `RemoveFromContainer`,
  `EventManager.cpp`'s `OnSell`, `GameObjects.cpp`'s `GetInventoryItems`). The reviews of #384
  added the lookups by id over such an entry (`InventoryInfo.h`'s `ContainerFindRefId`), changing
  only the stop: the counts stay xNVSE's in both presets. The reviews of #388 (the coordinator's
  decision, 2026-11-10) widened the row to a reference handed to a script with parts missing: an
  inventory reference with no base form or cell (`Commands_MiscRef.cpp`'s door teleport and
  parent cell commands), and a door with no teleport data, linked door or lock data
  (`GetLinkedDoor`, `SetDoorTeleport`, `SetOpenKey`). The coordinator's decision, 2026-11-10
  (the MiscRef batch's cell scans and owners): the ownership tests' missing cell and base form, a
  cell reference without a base form in the scans, and `GetNextRef` on a scan record that has ended
  in the console or was never built (read from `Commands_MiscRef.cpp`'s `CellScan` and the shipped
  DLL, where a new record's iterator alone is zeroed; not run in the real game) went under this row
  rather than a new one: few switches, and no player would want one of these on and its neighbour
  off. The same decision (the Misc batch, 2026-11-10): the door without a sound, the leveled entry without a form and `GenericCheckForm`'s empty node (read in xNVSE's source and the shipped DLL, `10035F30`, `10034835`, `100354C6`; not run in the real game). And `IsRefInList`'s reference without a base form (the List batch, `10031B20`). Under the row only what would otherwise stop
  the game changes; where xNVSE answers, the port answers the same in both presets. Vanilla is
  1:1 with xNVSE, its stops included.
- **Script array and string size caps, missing array guard, array cycle guard** (the rows
  above): the coordinator's decision, 2026-11-08 (review of #346). Vanilla is xNVSE's string
  and array commands as they are, their crashes included, except an outright hang or an
  allocation without end, which is capped in every preset; every other difference is one of
  these rows, on by default. The out-of-memory stop (an array past 33,554,432 elements, a
  string past 1 GiB): the coordinator's decision, 2026-11-08 (follow-ups to #346); vanilla
  stops where xNVSE's 32-bit process would, instead of taking the computer's memory. The format
  strings' part (issue #357): the coordinator's decision, 2026-11-08: where the C runtime
  crashes, ends the process or needs output without bound, the size caps row makes the text
  safely and vanilla stops the game. That a refused format ends the game was measured in the real
  game (xNVSE 6.4.9 with JIP LN 57.30: `sv_Construct "refused [%Ld]" 5` ends it with
  0xC0000409, the next line never runs); the memory limit was measured in a 32-bit harness and
  moves a little from run to run.
- **Script list and scan guard** (the row above, once "Script inventory list guard"): the cell
  scans' part (the coordinator's decision, 2026-11-10): xNVSE keeps a scan's position as two signed
  bytes and its depth as an unsigned byte (read in the shipped DLL, xNVSE 6.4.9's `nvse_1_4.dll`:
  the scan record's constructor and `NextCell`, whose end test compares the byte widened to 32 bits,
  less the cell's own x or y, with the depth); past 127 the byte wraps and the test is never met.
  The hang was read, not run in the real game. With the row the walk ends when it is back at its
  starting position (it has been through every position it can reach, each once, at most 65,536),
  so `GetNumRefs` and `GetRefs` count and list the references of the cells passed, and
  `GetFirstRef`/`GetNextRef`, which walk only until they find a reference, go on answering the
  same references round and round as xNVSE does (in both presets): only a call that goes the whole
  way round from where it began without finding one is the hang, and with the row it answers 0 (from
  the review of #409). A depth that ends is walked as xNVSE walks it in both presets. The name buffers' part (the coordinator's decision, 2026-11-10, the Misc batch): read in xNVSE's source and the shipped DLL (`GetAgeClass`'s buffer at `ebp-0x100` with the saved frame above it; `AddAnimation`'s at `ebp-0x104` and `DelAnimation`'s at `ebp-0x110`, the form argument and the command's counters above them); not run in the real game. `GetAgeClass`'s stop is exact (xNVSE faults there). For `AddAnimation` and `DelAnimation` the vanilla stop at 256 bytes is a deviation the coordinator chose (the review of #415): `AddAnimation` at 256 bytes does not stop in xNVSE but adds the name followed by run-dependent bytes (the form pointer's and the frame pointer's), its first real fault at 257 bytes without a form argument and 260 with one; `DelAnimation` from 256 to 264 bytes compares the first 256 bytes and then the node's index byte, so it can delete only the list's first name, its first fault at 265 or 272 bytes. `AddAnimation`'s answer depends on the run and cannot be reproduced; `DelAnimation`'s is fixed by the list and could be, but its stop is kept with `AddAnimation`'s as one rule, since no script means to give such a name. The Game batch's 512-byte names (2026-11-10, the same rule; read in the shipped DLL, not run in the real game): `IsModLoaded`'s buffer (`ebp-0x200`) has the saved frame right above it, so its stop is exact. `GetNumericGameSetting` and `GetNumericIniSetting` (`ebp-0x208`) have the 8-byte number above it, written only after the name is used, so xNVSE reads names of up to 519 bytes whole and faults from 520; `SetNumericGameSetting` and `SetNumericIniSetting` (`ebp-0x204`, the float read after the name above it) and `GetModIndex` (`ebp-0x204`, the name's own pointer stored above it after the read) look up a different name from 512 to 515 bytes and fault from 516. The form lists' part (the coordinator's decision, the reviews of #415 and #420): the same bound as the inventory walks (1,048,576 nodes, `invref::MAX_LIST_NODES`); a walk the row ends answers what it found so far (a count, no index, no node removed, the calls made). The inventory lists' part: from the review of #365, 2026-11-09. The game's
  own lists never run back into themselves; the bound only turns a hang into a stop, or with the row
  into the end of the walk; `GetPaired` (`Commands_Inventory.cpp`) asks again with an index its
  search did not count on, so it ends at the first such answer (the review of #384). The hotkey
  list's part (the coordinator's decision, 2026-11-09, from the review of #380): xNVSE's
  `SetHotkeyItem` gives a stack with no extra data a `new ExtraDataList()`, all zero, and the game
  frees a stack's lists through their vtable (`ItemChange::DeleteAllExtra`, `004BC780`). Measured in
  the real game (xNVSE 6.4.9 with JIP LN 57.30, run `hk1`): `SetHotkeyItem 8` on the player's
  stimpaks, then all of them removed, ends the game with an access violation (0xC0000005). With the
  row the list gets `ExtraDataList`'s vtable (`010143E8`, named by its RTTI); the stack still counts
  one more item, as with xNVSE (run `inv4c`). The token commands' part (the coordinator's decision,
  2026-11-09): xNVSE's `GetItemWithHealthAndOwnershipByRefID` (`InventoryInfo.cpp`) looks for the
  item's stack in the changes, then in the base container, and there reads `pEntryData->type` with
  no entry and adds 1 to `*inOutIndex` with no index. Measured in the real game (run `inv6r1`):
  `player.GetTokenValue` of the Pip-Boy, the first entry of the player's base container, ends the
  game with an access violation (0xC0000005). With the row the search goes on without those two
  reads: the health is the found item's own, nothing is counted on, and the command answers as for
  any item; an item with a stack of its own is not touched by this. (Container changes without
  data, which xNVSE makes itself after `CopyIR` or `RemoveMeIR` into a container that had none, are
  read as no changes in every preset, as xNVSE reads them: not a fix.)
- **Game commands read xNVSE's argument expressions** (the row above, ADR-0016 §5's
  `xnvse.extract_args`; the coordinator's decision, 2026-11-19, from the reviews of #792): xNVSE
  6.4.9 jumps from the game's argument reader to its own for every line (`OverrideWithExtractArgsEx`,
  `Hooks_Script.cpp`). The port does so for a game command's line only where it holds an inline
  expression: the translated reader (`005accb0`) tests each parameter's first two bytes for `0xFFFF`
  and only there asks seam `005ACD0D`; with the row the read then starts again from the line's start
  with xNVSE's reader, which stores every argument again and moves past them. A line without one is
  the game's read, byte for byte: xNVSE's reader differs from the game's in small ways (it drops the
  calling and containing references, makes its own form type checks, resolves `$` string variables,
  reads `%e` as an empty text), and those reach only lines with an expression. A `0xFFFF` at a
  parameter's start can only be an expression, as xNVSE's reader takes it too: no marker byte of the
  game's is `0xFF`, a string's length is at most 512, and the 16-bit codes come from short tables.
  The compile's part: a command inside `set`, `if` or `elseif` is compiled on a line the game builds
  on the stack (`005b1570`) without its command word; seam `005B17DD` writes the opcode there, in
  both presets, so a plugin command's argument in parentheses compiles there too. At run time a
  command inside such an expression reads its arguments from the script's own data at its line's
  offset (seam `005949D4`, xNVSE's `ExpressionEvalRunCommandHook`), not from `CExpression::Eval`'s
  copy of its token on the stack (one address for every line, which lambdas and error offsets
  would share): in both presets for a plugin command, with the row for a game command. Off (vanilla),
  the game's reader reads such a line as the original does without xNVSE's run-time half: a mod
  compiled with xNVSE's GECK that uses an inline argument on a game command's string parameter
  crashes the game there, as it would without xNVSE.
- **Input** (I-11): the queue of menu keys is the size caps row's (review of #362); otherwise no
  row. xNVSE's DirectInput hook stops the game only on calls the game never makes (a buffered read
  that peeks with records, a mouse read of another size, a record size other than DirectInput 8's);
  every keyboard and mouse read the game makes goes through it as with xNVSE, in both presets.

