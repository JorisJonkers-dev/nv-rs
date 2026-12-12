### UI Organizer

UI Organizer (UIO) 2.30, the NVSE plugin by jazzisparis that UI mods (HUD additions, MCM, the JIP
companions' HUD, Stewie's tweaks menu and many more) rely on, is built in as `crates/uio`
(`measure/uio/PLAN.md`), translated from its source (commit `426d963`, the source of the shipped
DLL), MIT licence. It is a row: it changes how every menu file is read. Parts 1, 2 and 3 are in:

- **When.** Where UIO's patch in `InterfaceManager::Initialize` (`0070a049`) runs `UIOLoad`: once,
  right after the interface manager is made, before any menu loads.
- **The lists.** `Data\uio\supported.txt`, then each `Data\uio\public\*.txt` in the order the folder
  search gives them, read as UIO reads them (loose files, never the archives; a list larger than
  UIO's 1 MiB buffer counts as unreadable here, where UIO overruns it). UIO's own `supported.txt` (its
  list of the UI mods it knows, 35 entries, from the UIO 2.30 download, MIT) is built in unchanged
  (`crates/uio/data/supported.txt`): a `Data\uio\supported.txt` in the game folder wins (a player's or
  a newer UIO's list); when none opens, the built-in one is read in its place, first and the same way,
  so UI mods that rely on UIO's list work without the file being copied in. Lines come in pairs: `path:Menu`
  or `path:Menu:tile` or `path:@file:tile` or `path:@prefabs\file` (end of file), then a condition
  line; `;` lines are skipped anywhere; `path` must exist as `Data\menus\prefabs\path`. Conditions are
  UIO's: tab-separated (a public list's spaces become tabs outside file names), `true`, `darn`, `vui+`,
  `ohud`, `#file`, `?Plugin.esp` (any line of `plugins.txt`), `!`, brackets, and `&&`/`||` read left to
  right that skip the rest of the line (or bracket) once decided, as UIO's do.
- **The patch.** Each target file's text (as the game reads it, from archives too) gets
  `<include src="path"/>` before the closing tag of its tile, in UIO's order, with UIO's quirks
  (a self-closing named tag opens a tile; text after the last tag is dropped; an `<include>` already
  listed for that tile, or of an `includes_` file, is removed). Nothing is written to the game's
  folder: the patched texts stay in memory, as UIO 2.30 keeps them.
- **The reader.** `Tile::ReadFile` (`00a01b87`) reads every menu file through UIO's reader: a patched
  file's text (a patched prefab at every read, a patched menu too, except the seven menus whose parse
  UIO does not keep, which a later read takes from the file again, as with UIO), its `<include>` tags
  replaced by UIO's own rules (the tag ends at the first `>` 20 bytes in, a path under 5 bytes is
  dropped, a missing prefab inserts nothing). A file the game cannot find goes to the game's own read
  (UIO passes no storage on there, and the game then fails).
- **Its XML reader.** The text is parsed by UIO's own reader in place of the game's
  (`ResolveXMLFileHook`): game setting values (`&-sName;`, `&-fName;`, `&-iName;`), trait constants
  (`&name;`) and a mod's own `_name` traits (registered as they are met), each item typed as UIO
  types it. Its parse cache keeps a menu's parse for every later read (all but globals, the six menus
  the game keeps open and `jip_temp.xml`), and sets `ReadFile`'s keep byte so the game neither
  deletes that parse nor lets the menu delete its templates.
- **JIP's `InjectUIComponent`.** UIO's export `UIOInjectComponent`: menu XML given as text is cleaned
  by the game, its includes expanded, and read into the tile under the name `jip_temp.xml`, from
  memory. Without UIO, JIP writes `jip_temp.xml` into the game's folder and reads it; nv-rs never
  writes there: with the row off the text is cleaned by the game as that file would be and handed
  to the same `Tile::ReadFile` through the game's own menu file map (`Menu::XMLHash`), so
  `InjectUIComponent` and `AttachUIComponent` make the same tiles with the row on or off.
- **Where it differs from UIO on purpose.** Include loops end at 64 levels, an expansion at 64 MiB
  (after which that read fetches no further include) and at 10,000 files read for one read's
  includes (UIO runs out of stack or memory, or reads on without end); a path longer than UIO's
  128-byte buffers hold (a list's path, an `@` target or `#file`, an include's `src`: over 127
  bytes with the folder in front) names no file, where UIO overruns the buffer, and nothing longer
  than Windows' `MAX_PATH` is handed to the game; bracket nesting is not limited to UIO's 16 levels
  (UIO overruns its array); expanded texts are kept up to 64 MiB in all, the rest expanded again at
  each read (the same text); its reader's items are 0x18 bytes (UIO makes 0x14 and the game's own
  reader writes past them), a text over 65,535 bytes is copied whole, a file gives at most 1,048,576
  items and a failed allocation ends its parse; UIO's log files and its developer settings
  (`Data\uio\settings.ini`: `bDebugMode`, `sDoNotCache`) are left out.
- **Its tile operators** (part 3). `UIOLoad` registers `ge`, `ne`, `le` (other names for `gte`, `neq`,
  `lte`) and 17 new operators, `neg`, `recipr`, `land`, `lor`, `shl`, `shr`, `bt`, `sqrt`, `pow`, `sin`,
  `cos`, `tan`, `asin`, `acos`, `atan` (degrees), `log`, `rand` (from the game's random generator). Its
  jump table in `Tile::Value::CalculateValue` (`00a0968c`) then runs every operation, the game's 23 in
  UIO's own single-precision code (as with UIO: an unordered comparison answers 1 for `eq`, `lt`, `lte`;
  `floor`/`ceil` go through a 32-bit integer; `round` adds 0.01 before rounding; `or` with a text looks
  at the value only). The new operators reach a menu with part 2's parser (the game's own refuses them).
- **Text zoom** (part 3). A text tile's `<zoom>` scales its text (`TileText::MakeNode`, `00a221f8`): laid
  out at its wrap width and limit divided by zoom/100, the text drawn at zoom/100, its size multiplied
  back. As in UIO, only a text whose wrap width is under 2,048 pixels is laid out narrower: a wider
  one (or one without a wrap width on a screen 2,048 or more wide, where the screen's width is used)
  keeps its full width and line breaks, is drawn at zoom/100 all the same, and its size is still
  multiplied back. A zoom change rebuilds the text (`Tile::FinalPostParse`, `00a03923`). The HUD's five hardcore
  texts no longer set a zoom (`HUDMainMenu::Create`, `0076f688` and four more), so they keep their size.
- **Where part 3 differs from UIO on purpose.** `mod` of -2147483648 by -1 gives 0 (UIO's division
  faults there and the game stops).
- **Installed.** Switched on, xNVSE lists it as "UI Organizer Plugin", version 230, as `IsPluginInstalled`
  and `GetPluginVersion` see the DLL; built-ins ask `uio::on` where JIP and Stewie's tweaks ask for its
  DLL.
- **What it says in the play log** (`crates/uio/src/report.rs`; in place of UIO's own
  `ui_organizer.log`). Once its lists are read: the list files read (and any that would not open),
  where `supported.txt` came from ("supported.txt: built-in list (35 entries)" or "from
  Data\uio\supported.txt"), the additions by menu file
  and tile, a target file the game could not read or a tile not in it (or one UIO's reading opens but
  never finds the end of), and each entry left out with the reason ("oHUDPatches.txt:
  UIOPatches\GrenadeKey.xml not added: Prefabs\GrenadeKeyHUD.xml is not installed"; a condition line
  starting with a space is said to be read as false, as UIO reads it). At most 40 list files, 40 added
  paths, 40 problems and 40 entries left out are named, the rest counted. One more line when the first
  file with additions put in is read (its count is of the additions actually put in). Off, no line.
  The lines change nothing UIO does.

