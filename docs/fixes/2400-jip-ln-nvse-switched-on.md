### JIP LN NVSE switched on

JIP LN NVSE 57.30 is built in (`crates/jip`) and answers "installed" in the fixes preset, together with
MCM's plugin (`NV_MCM`), UI Organizer (`NV_UIO`) and the co-save keep row (`NV_COSAVE_KEEP`): the mods
that need JIP find it, and most of them need the other three too (oHUD needs UIO for its patch list and
MCM for its menu). In vanilla it answers "not installed", so a mod that needs it stops with its own
"requires JIP" message, as without the plugin. The row `NV_JIP_INSTALLED` (Fallout.ini `[nv-rs Fixes]
bJIPInstalled`, written as 1) switches it. Turned on after the in-game pair (JIP off against on on the
short route, with a check file run by JIP's script runner, and a staged fight: both passed).

How to turn it off in the fixes preset: `bJIPInstalled=0` in `Fallout.ini`'s `[nv-rs Fixes]` (Play.exe
writes it there for a `settings.ini` line `NV_JIP_INSTALLED=0`). The run stays a play run: the fixes
preset, and real threads unless `[nv-rs Threads] bSteppedThreads=1` (see below); MCM and UIO keep their
own keys (`bMCM`, `bUIO`). The variable `NV_JIP_INSTALLED=1` is for scripted and test runs only: a switch's variable makes the run a test, which alone runs the
vanilla preset with stepped threads, and in vanilla the co-save does not keep other plugins' sections
(`NV_COSAVE_KEEP` is off).

With the switch on:
- A mod finds JIP: `IsPluginInstalled "JIP LN NVSE"` answers 1, `GetPluginVersion` and
  `GetLNVersion` JIP's version 57.30, and JIP is in xNVSE's list of loaded plugins.
- All of JIP's 1,117 script commands work (1,115 and its two version commands, `GetLNVersion` and
  `GetNVSEVersionFull`, counted apart as README counts; `SetLinkedReference` holds two slots), with their hooks and events (README's list), and JIP's
  versions of xNVSE's commands; JIP's versions of seven of the game's commands follow their own row
  (`NV_JIP_VANILLA_CMDS`).
- 174 of JIP's 183 game patches (below; three more are folded into others and six do nothing on this port): JIP's own always-on ones go in, its fixes follow the row
  `NV_JIP_GAME_PATCHES`. JIP's co-save section is read and applied (its script variables, linked
  references and the rest), as JIP does.
- JIP MiniMap's start (`InitMiniMap`, from that mod's script only) and the seven code patches JIP writes
  for it then: the small cell extent for `uGridsToLoad` up to 5, JIP's own update of the cells' seen
  bits (the fog of war) in place of the game's, the found location's name with the minimap's markers of
  its cell let go, flags when the quest targets or the placed marker change, and the local maps'
  texture format reset with the renderer. `UpdateMiniMap` draws the map as JIP does: the zoom, the
  world map's markers by cell around the player, the nine local maps (the cells around the player, or
  an interior's sections) drawn into JIP's own textures and kept (at most 60, then the oldest let go
  down to 42), the fog of war over them, the door and quest markers, and the player's marker turned.
  JIP 57.30 writes no cache of local map pictures (its `SaveLocalMapTexture` is not called: the calls
  are commented out), so the port writes none either. Three JIP slips are not copied: JIP keeps
  pointers to its world marker tiles while the list holding them can grow and move, so a cell's markers
  could point at freed memory (the port keeps their places in the list); a kept map drawn again frees
  its old texture while JIP's "first map" can still point at it, so the clean-up above 60 maps could
  start from freed memory and delete the newest maps (the port moves "first" on before the old texture
  goes); and a local map slot with no cell keeps its old texture, which the clean-up or a colour change
  may have deleted (the port clears it, as `InitMiniMap` leaves it).
- JIP's INI and file commands (`ReadArrayFromFile`, `WriteStringToFile` and the others) keep a mod's files
  in the port's own folder beside the saves, never in the game's folder; oHUD's INI option (shown in MCM
  once oHUD finds JIP) has its commands.
- JIP's text input menu (`ShowTextInputMenu`): JIP takes its typing and OK hooks out of the game's text
  edit menu only when its OK is clicked or `CloseActiveMenu` closes it, so after any other close (Esc,
  a load, another menu) the game's own text edit menu (naming a character, a sign) gets JIP's routines
  and JIP's script. A JIP slip, not copied with the missing-data guard row (`NV_NVSE_NULL_GUARD`, the
  fixes preset): a menu that is not the one JIP opened gets the exe's own key, frame and click, and
  JIP's hooks come out; off (vanilla), as JIP. With the size caps row (`NV_NVSE_SIZE_CAPS`) a
  65,535-byte `SetTextInputString` keeps 65,534 bytes and a full text takes no more characters (JIP's
  16-bit length wraps and writes past its block); off, as JIP (a longer text keeps its length's low 16
  bits: 70,000 bytes keep 4,464).

Not yet, with the switch on:
- JIP's game patches: every one that does something on this port is in (its fixed-string pool, G43, too: group
  GT below). (Its three null checks, G01, and its
  lights on projectiles, muzzle flashes and explosions, G95 to G97, are in with JIP: the tables below; the
  third place of the null checks changes nothing, the game's loop already stops there.) (`ToggleDepthClear`'s patch, G128, is in with JIP: the
  frame's depth clear before the first-person view is a seam the command's switch answers; a skipped clear
  still marks the world as drawn for the new lighting and the sun shadows, so the first-person arms and
  weapon still neither cast nor take the sun's shadows.) Not built, because they do nothing on this port:
  four tiny functions JIP shortens, which the port's code already answers directly (G36); the expression
  buffer the built-in xNVSE already grows with the same bytes (G05); JIP's start-up hook, which hands back
  the same camera and only fills JIP's own copies (D08); the editor's two (E1, E2), as the port does not run
  the editor; NVAC's alerts (O15) and Enhanced Camera's ground fix, which patch DLLs the port does not load.
  (Its start-up order change, D02, and its skip of a busy script runner's log, G24, are in with JIP: the
  tables above.)
- With real threads JIP's own data no longer makes a thread wait (its aux variables and item data have
  their own locks, and xNVSE's string variables, which `AuxVarGetFltCond` reads its name from, have
  theirs, as in xNVSE), but a mod's event script run from another thread (JIP's actor, world and UI
  event hooks) still uses xNVSE's shared state: that thread waits for the main thread a moment (a
  possible hitch), not a stop. Running a script touches xNVSE's call stack and the game's code
  throughout, so it stays one thread at a time (xNVSE itself puts off its own event handlers fired on another
  thread until the main thread runs them).

Nothing changes with the switch off: JIP is put in exactly as before the row (the same records, handlers,
seams, wraps, vtable slots and plugin list; the patch word 0), checked by `jip`'s `switch_tests` and the
host's `jip_installed_*` tests (audit `measure/jip/AUDIT-3.10-switch.md`).

