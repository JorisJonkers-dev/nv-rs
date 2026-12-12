### JIP LN NVSE's game patches

The row `NV_JIP_GAME_PATCHES` (Fallout.ini `bJIPGamePatches`) holds every change JIP LN NVSE 57.30
(jazzisparis) makes to the game's own code for every player, as step 3.9 builds them; each is put in
only while JIP answers "installed" (step 3.10) and the row is on. Patches that only answer JIP's own
commands are part of JIP in every preset and are not listed here. A few of JIP's own always-on
patches do change what a player sees; those are in whenever JIP is installed, whatever the row says
(as JIP itself does), and their entries below say so and what a player with JIP gets. The switches are read as JIP reads
them: `GetPrivateProfileSectionA("GamePatches", ..., "Data\NVSE\plugins\jip_nvse.ini")` (a path in
the game's folder), a switch on unless its value starts with `0`, and with no such section (or one
with only notes) JIP's defaults: `bIgnoreDTDRFix`, `bProjImpactDmgFix`, `bGameDaysPassedFix`,
`bHardcoreNeedsFix`, `bNoFailedScriptLocks`, `bDoublePrecision`, `bQttSelectShortKeys`,
`bVoiceModulationFix` and `bSneakBoundingBoxFix`, the same as the settings file JIP's authors publish.

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| "Store parent TESTopic for every TESTopicInfo" | `0061ccd0` (`0x61CD16`), `0061ceb0` (`0x61CEEE`, the port's record dropped), `0061cff0` (`0x61D041`), `0061dbd0` (`0x61E086`), `0061a310` (rewritten) | `TESTopic::GetOwnerTopic` answers the topic an info's load linked it into last, kept in a record beside the info (JIP adds a word to the info; the port keeps its size), instead of walking every topic for the first holding it; `ClearData`, the dialogue's responses, the topic conditions and JIP's dialogue topic events see that topic. Differs from the original only for an info a plugin links under two topics | 3.9a |
| "Cmd_Execute >> *result = 0 by default" | `005ac7a0` (`0x5ACB9D`), `005e1550` (`0x5E16C3`, `0x5E2329`) | A script command's result starts at 0 before its handler runs, for every command (the original leaves the previous command's value there; xNVSE zeroes it only for its own commands), so a command that sets nothing answers 0 | 3.9a |
| "Adds NULL pointer checks" (three `SAFE_WRITE_BUF`s: `0x559450`, `0x5A8ECF`, `0xB707E0`) | the folded "first word" getter `00559450` (the translation and its typed form, which every typed caller inlines), `005a8ea0` (`0x5A8ECF`), `BSShaderLightingProperty::GetNumberofActiveNonShadowLights` `00b707d0` (`0xB707E0`: the translation and the draw family's typed form, which the world draw runs on every renderer) | With the row on: a null object handed to the game's "first word" getter answers 0 instead of crashing the game (JIP's `test eax, eax`), and a light without its light data (a null `+0xF8`) in a lit object's light list is left out of the count of its lights instead of crashing the game (JIP's `test esi, esi`; the lit objects' shader passes count them every frame). The second place changes nothing: the game's own loop in `005a8ea0` already stops at a null item, and JIP's bytes only put the loop's one call of the next-node read (`00726070`) inline and add a null test that always passes there; the two other calls and the loop's exits stay as they are, so the port runs the game's code there (a hook on `00726070` is not reached from this loop with JIP in the real game either, so nothing a mod could rely on is lost). With JIP installed and the row off, the game's reads are unchanged (G01) | 3.9 G01 |

Each group of step 3.9 (`measure/jip/PLAN-3.9-groups.md`) lists its patches under its own heading, as a table
like 3.9a's above (JIP's comment, exe places, what a player with JIP gets, built), with JIP's credits
(Stewie, carxt, lStewieAl, TrueCourierSix) where JIP gives them.

#### GA: UI: HUD, messages, text, start-up INI

All fix rows (in with the row `NV_JIP_GAME_PATCHES`, off in vanilla) but `bLoadScreenFix`, a switch of `jip_nvse.ini` read when that row is on, and G55 and G129, JIP's own (G129's two
guards of nv-rs's own follow the row); with JIP installed and the row off, each fix row's place runs the exe's code unchanged.

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| "Increase buffer size for GetPrivateProfileString" (`SafeWrite8(0xC44405, 4)`) | `INISettingCollection::ReadSetting` `00c44280`, `0xC44405` | A text setting in an INI file longer than 255 characters is read whole (up to 1,023); the game cuts it at 255 | 3.9 GA-2 |
| "Increase max trait description length to 0x400 characters" (four writes from `0x7E6EA6`) | `TraitMenu::DoEnter` `007e6ea0`, `0x7E6F04` | A trait's description in the character creation trait menu may be up to 1,023 characters; the game closes on one longer than 511 (the description is built with bounded string calls whose overflow ends the process), and with JIP it still closes above 1,023. JIP's own buffer address bytes put its buffer below its stack frame; the port gives the 0x400 bytes inside the frame | 3.9 GA-2 |
| "TileMenu::DoDestroy fix for OnMenuClose" (`SafeWrite16(0xA1F035, 0x30EB)`) | the menu tile's destructor `00a1eff0`, `0xA1F035` | A menu that is destroyed keeps its "open" mark until it is gone, so what runs as it closes (the `OnMenuClose` events, `MenuMode` tests) still sees it open | 3.9 GA-2 |
| "NULL check for perk activation text" (11 bytes at `0x7AA80F`) | the activation choices `007aa720`, `0x7AA80F` | A perk's activation choice with no text is left out of the activation menu instead of crashing the game | 3.9 GA-2 |
| "Enable console prints in the loading menu" (`SafeWrite16(0x71D0D2, 0x1BEB)`) | `MenuConsole::Print` `0071d0a0`, `0x71D0D2` | Console lines printed while a loading screen is up are kept (the game drops them) | 3.9 GA-2 |
| "Fall back to the vanilla CharGenQuest if the INI one is invalid" (`InvalidChargenQuestFixHook` at `0x7D333B`) | `StartMenu::ConfirmNewGame` `007d32b0`, `0x7D333B` | A new game whose starting quest setting names something that is not a quest starts the vanilla one (`0x102037`) instead of going back to the menu. If even that quest is missing the game goes back to the menu (JIP would start a missing quest) | 3.9 GA-2 |
| (none; `ToggleConsoleHook` at `0x70E5FE`) | `InterfaceManager::Idle` `0070c4a0`, `0x70E5FE` | The console key (the grave-accent key, DIK 0x29, whatever the key bindings say) opens and closes the console also while a controller is connected; the game ignores it then (its query answers 0 while the gamepad flag `0x11F35C8` is set). Once per press, as in the game | 3.9 GA-2 |
| (`InitJIPHooks`: `ClearHUDOrphanedTiles` at `0x7704AE`) | `HUDMainMenu::DoIdle` `00770430`, `0x7704AE` | HUD elements whose 3D was taken off the screen are destroyed each frame instead of being left behind | 3.9 GA-2 |
| "Increase corner message max text length to 0x203 characters" (16 `SafeWrite8`s, `0x7753B8` to `0x77582B`; a fix row) | `fn_00775380` (queueing a HUD corner message), `HUDMainMenu::DoIdle` `00770430` (`0x7714DA`), `HUDMainMenu::HideMessage` `007756e0` | A corner message (the top-left notices, `ShowMessage`, `MessageEx`) of up to 515 characters is shown. In the game one longer than 259 characters ends the game (the queue's `strcpy_s` fails and the invalid-parameter path closes the process); with JIP the same happens above 515. The icon path and sound name keep their 259-character limits (above that the game ends, with JIP too). JIP's `MessageExAlt` cuts its message to the queue's buffer (259 characters, 515 with this row on). With JIP installed and the row off, the game's record is used unchanged | 3.9 GA-3 |
| (none; `RolloverWeaponHook` at `0x777123`) | `HUDMainMenu::SetInfoForRef` `00775a00`, `0x777123` | A weapon lying in the world that has a weapon mod on it shows "+" after its name when you look at it, as it does in the inventory lists; the game shows the plain name. Difference from JIP: on a name of 259 characters (the buffer's limit) the "+" is left off; JIP writes it past the buffer. With JIP installed and the row off, the game's test runs unchanged | 3.9 GA-4 |
| (none; `GetVATSTargetDTHook` at `0x7ECE32`) | `VATSMenu::DoIdle` `007ec810`, `0x7ECE32` | In V.A.T.S., the damage threshold shown beside the target's name (with the perk that shows it) is the damage threshold of the last hit JIP's hit damage (its `bIgnoreDTDRFix` option) worked out (any attacker, any target; as in JIP), a negative one as 0; until JIP's hit damage has reckoned a hit, the game's own figure. With JIP installed and the row off, the game's figure is shown unchanged | 3.9 GA-5 |
| (none; `QueueUIMessageHook` at `0x70535C`) | `QueueUIMessage` `007052f0`, `0x70535C` | Every corner message the game itself shows (item added, quest updated, and the like) stays up for the default message time, 2 seconds unless a mod sets another with `SetDefaultMessageTime`; a mod's own messages (xNVSE's `MessageEx`, JIP's `MessageExAlt` and its equip messages) keep their own time, as with JIP. With JIP installed and the row off, every message keeps the time its caller gives | 3.9 GA-6 |
| (none; `MaxMessageWidthHook` at `0x7A9AEE` and `0x7A9C45`; JIP's own, with `MessageBoxExAlt`) | `MessageMenu::LoadNextMessage` `007a92e0`, `0x7A9AEE` (the room for the text), `0x7A9C45` (the box's widest) | JIP's own: in whenever JIP is installed, the row on or off. While a box shown by `MessageBoxExAlt` waits for its answer, a message box's long message or long button labels wrap at, and the box is capped at, 1200 wide instead of the menu file's maximum (the number of buttons is unaffected); once every such box is answered (or the message menu is closed with JIP's `CloseActiveMenu`, which gives up every waiting box), the menu file's width again. As with JIP, a box dropped by the game itself (a save loaded while it waits) keeps the width at 1200 for the rest of the session (G55) | 3.9 GA-8 |
| (none; `InitFontManagerHook` at `0x70B285`, `SafeWrite8(0xA1B032, 0x59)`, the `xfonts` lists; JIP's own, with `SetFontFile`) | `InterfaceManager::InitSecond` `0070b240` (`0x70B285`, the font manager's start), `FontManager::CalculateStringDimensions` `00a1b020` (`0xA1B032`, its last font); the guards: the same place, and `Font::Load` `00a15320` (`0xA154DD`, the size read) | JIP's own: in whenever JIP is installed, the row on or off. The game has 8 fonts; with JIP it has 89: fonts 1 to 8 as the game's, 9 none, and 10 to 89 from the lines `<number>=<font file>` of the `.txt` files in `Data\NVSE\plugins\xfonts` (also read from the port's own folder beside the saves; the first line for a number wins, and a font file that is not there or does not load leaves font 3 in that place). A font file is loaded once whatever numbers use it, and text can be measured in any of the 89 fonts, so a mod's interface can use its own fonts; `SetFontFile` swaps a font for another file, a game font's file included (G129). Two guards of nv-rs's own, with the row on (with JIP and the row off, as JIP): text measured in font 9, the slot JIP leaves empty (a mod's `GetStringUIDimensions` with font 9), is treated as a font out of range and measures as nothing, where with JIP the game reads through the empty slot and crashes (the port stops there with the row off); and a font file longer than the game's font data block (14,632 bytes: a malformed mod font from the `xfonts` lists or `SetFontFile`) is read only to the block's end, where the game reads it whole and writes past the block into its heap | 3.9 GA-9 |
| `bLoadScreenFix` (off by default; `GetSuitableLoadScreensHook` at `0x78AC60`, `PickLoadScreenHook` at `0x78A79B`; JIP sorts the data's load screens into those made for places and the generic ones when the switch goes on, at `DeferredInit`) | `LoadingMenu::BuildCandidateList` `0078ac60` (rewritten), `LoadingMenu::MakeLoadScreenList` `0078a5a0` (`0x78A79B`) | Loading screens made for a place are shown there on their own: the game mixes in generic screens whenever it found fewer place screens than its limit, JIP only when no place screen can show there. In the overlay mode the game's flagged screens are taken from the generic ones only; while only type 3 screens are wanted (`0x11D8907` or the OS globals' byte +2), a place screen of another type is left out as the game does. Difference from JIP: with no place screens in the whole load order JIP's walk runs on past its empty list; here it takes the generic ones. With the switch off (or JIP not installed), or before the lists are made, the game's choice is unchanged | 3.9 GA-7 |

Seams for other groups' rows: G06's `0x77765A` (the HUD's action
text in `SetInfoForRef`; group GH2's row and handler, listed under GH2 below); O14's `0x770B0E`
(`DoIdle`'s sneak test, asked with `bSneakBoundingBoxFix` on; group GX's row and handler, with its
second site `0xC72EA3`: listed under GX below); G108's `0xAE5648` (the audio manager's message kind 54, which the
game ignores; group GW's row and handler, listed under GW below).

#### GB: UI: item lists, repair, pad dead zones

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (`DeferredInit`, when its XInput hook is in: `SafeWrite32` of `&s_deadZoneLSg` / `&s_deadZoneRSg` over the operand of eleven `FCOMP double ptr [0x010718F0]`) | left stick, nine: `00741500` (`0x7416D6`, `0x741705`), `007908f0` (`0x790966`), `00799790` (`0x799861`, the map's zoom), `007bd2a0` (`0x7BD47D`, `0x7BD4A0`, `0x7BD4DD`), `0094a8c0` (`0x94AB59`, `0x94AB88`, the free camera's move axes); right stick, two: `0094a8c0` (`0x94A93C`, `0x94A95F`, the free camera's look axes) | JIP's own: in whenever JIP is installed, whatever this row says (as JIP). The caravan, lockpick, map-zoom and roulette menus and the free camera's movement test the left stick against JIP's left dead zone, a double that starts at the game's own 7849 (no change until `SetDeadZoneLS` is built). The free camera's look axes use JIP's right dead zone, 8689 where the game uses 7849, so a slightly larger right-stick movement is needed before the free camera turns (group GP's four free-camera seams) | 3.9 GB-1 |
| (none; `RefreshMapMenuHook` in `InitGamePatches`) | `0079dbb0` (`0x79DF73`: `MapMenu::AddMapIcons`, before the map is centred on the player icon) | JIP's own: in whenever JIP is installed. Nothing changes by itself: the map is centred as in the original unless JIP's item-list refresh asked to leave it where it is, once (that refresh: `RefreshItemsList`, and `RemoveMe` giving the player an item, G60) (G87) | 3.9 GB-2 |
| (none; `ProcessGradualSetFloatHook` and `SafeWrite8(0xA081A8, 6)` in `InitGamePatches`) | `00a080d0` (`0xA08718`, `0xA0871C`: `Tile::UpdateFadeControls`' fade types 5 and 6) | JIP's own: in whenever JIP is installed. Interface fades of JIP's two extra types (made only by `SetUIFloatGradual` with mode 3 or 4) run: the value moves from the start to the end over the time and then goes back to the start value, again and again for mode 3 (suited to turning images), once for mode 4. The original passes these types over, so before this such a fade did nothing. The game's own fades are unchanged (G88) | 3.9 GB-2 |
| (none; 8 bytes at `0x728E10` and `SafeWrite32(0x729616, 0x1030018)` in `InitGamePatches`) | the recipe menu's item information `00728da0` (`0x728E10`: the value, `0x729616`: the weight's format) | With the fixes row on, the crafting (recipe) menu shows an item's own value, where the original first scales it by condition (`00647c00` with 1.0), and a weight below 1 with two decimals (0.25, not 0.3); a value below 1 keeps one decimal, as in the original (G13) | 3.9 GB-3 |
| (none; `RecipeMenuAmmoEffectsHook`) | the same function (`0x7294DC`: its effects text) | With the fixes row on, ammunition in the crafting menu lists its effects (the ammo's own text, `00503a70`); the original shows none for ammunition, which has no effect list of the kind it reads (G68) | 3.9 GB-3 |
| (none; `IsDisposableWeaponHook`) | the recipe menu's crafting `007284f0` (`0x72880D`: is the crafted weapon disposable) | With the fixes row on, a crafted weapon counts as disposable (handed over plainly instead of through the item-condition step) when its type number is above 9, which JIP reads itself; for every weapon type of the game (0 to 13) this answers as the original's test, so nothing changes in the game (G100) | 3.9 GB-3 |
| (none; `InitBarterMenuHook`) | `BarterMenu::Create` `0072d250` (`0x72D661`: before the first fill of the lists) | With the fixes row on, the barter menu titles the vendor's side tab from its filter mode as it opens (the vendor's name in the "all" mode), as the game otherwise does only when the filter is changed (G56) | 3.9 GB-3 |
| (none; `BarterSellFixHook`, `FixVendorCaps`) | `BarterMenu::CompleteTransaction` `0072fd10` (`0x73005C`: before the vendor's caps are taken) | With the fixes row on, when the vendor pays the player and holds more than 32,767 caps (the most one stack's count can hold), the vendor's caps in the barter container are first split into stacks of at most 32,767, so the payment comes from the whole amount. When more than one cap is left over, new stacks hold it; a single cap left over gets no stack (as JIP). Difference from JIP: with no barter container data the port does nothing, where JIP would read through it (G64) | 3.9 GB-3 |
| (none; `QttMenuEnableWheelHook`) | `QuantityMenu::DoIdle` `007ac170` (`0x7AC179`) | With the fixes row on, the mouse wheel moves the count in the "how many" menu: up as the plus button, down as the minus button; the original ignores the wheel there (G69) | 3.9 GB-3 |
| (none; `ConstructItemEntryNameHook`, with 6 bytes at `0x72F337`) | the inventory's, container's and barter menu's `InitFunc` (`00782850` at `0x782876`, `0075d160` at `0x75D1A5`, `0072f210` at `0x72F33D`) | With the fixes row on, an item list entry of a weapon with mods reads "Name+" also when there is only one (the original marks a modded weapon only in a stack, and not at all in the container and barter lists), and a stack of more than one "Name (count)" or "Name+ (count)"; the modded test is JIP's (G79's routine, the mods of the reference that dropped it). As in JIP, the text is read from every form's name words (+0x34, +0x38) whatever its type, so for a form whose name lies elsewhere (a note: its model path there) a stack of two or more shows that text. Difference from JIP: a name longer than the list's 127-character buffer is cut, where JIP writes past it (G82) | 3.9 GB-4 |
| `bQttSelectShortKeys` (on by default) | the inventory's, container's and barter menu's `DoClick` (`0x780B09`, `0x75BF97`, `0x72D8B4`) and the container's weightless-item test (`0x75BF18`) | With the fixes row and JIP's switch on, holding Ctrl while choosing an item in the inventory (drop), a container or the barter menu takes one, and holding Shift takes the whole stack (in barter: all not yet traded), without the "how many" menu; without either key the game asks as usual. In the container menu's modes 1 and 2 (taking from the container's side), a weightless item that is not caps is no longer taken whole at once (the game's shortcut), so the quantity menu or the keys decide (O9) | 3.9 GB-4 |
| `bEnableFO3Repair` (off by default) | `InventoryMenu::IsItemRepairable` `00781860` (`0x7818B2`, and the byte at `0x7818D3`), the repair list's test in `004d4bd0` (`0x4D4C11`), `RepairMenu::InitFunc` `007b57f0` (`0x7B58DB`), `DoClick` `007b5b40` (`0x7B5CED`, and the byte at `0x7B5D05`), `RepairItem` `007b5d80` (`0x7B5DAD`) | With the fixes row and JIP's switch on, repair works as in Fallout 3: the player's Repair skill sets a cap (from `fRepairSkillBase` times 10 at skill 0 to `fRepairSkillMax` times 10 at 100, at most 100%); an item can be repaired only while its condition (rounded up) is below that cap; the repair list offers the exe's matching items, but another copy of the same unmodified item only when it is in no better condition than the broken one; the condition reached is JIP's formula from both conditions (the better one, `fRepairMin`, the worse one times `fRepairScavengeMult`, and the skill's share of `fRepairMax - fRepairMin`, in tenths), never above the cap; after a repair the menu stays open while the item's condition plus one is at most the cap (the game closes at 99%) (O2) | 3.9 GB-5 |
| (none; `GMST_INT(fRepairSkillMax) = 0x41200000` in `InitGamePatches`) | before `main` `0086a850` (`0x00ECC46B`: the C runtime's call of `main`, where xNVSE's loader loads xNVSE and its plugins; the port's `main` asks it first thing) | With the fixes row on, the game setting `fRepairSkillMax` is 10 where the game's own start-up makes it 9, so everything that reads it follows: vendors repair up to 100% instead of 90%, and repair costs and the repair menu's skill figures use 10. The value is set after the game's start-up values and before the data files load, as with JIP, so a plugin that sets `fRepairSkillMax` itself still wins (G112) | 3.9 GB-6 |
| (none; `DeferredInit`: `fullName.name = avName`, `callback4C = 0x643BD0`) | the Big Guns actor value's data (`0x11D61C8`, index 0x21) | With the fixes row on, once the game has started (JIP's deferred start), the hidden Big Guns skill gets its display name (its actor value name, as JIP copies it) and the skills' starting-value formula (`00643bd0`, the one Energy Weapons and the other skills have; the game gives Big Guns none), which works its value out from the character as the other skills' (D06). Deliberate difference: JIP makes the display name share the actor value name's text buffer, which the game frees twice when it deletes the actor values on quitting (the original's heap does not notice as the game ends; the port's stops the game there); here the display name gets its own copy of the text, the same name | 3.9 GB-6 |
| `bEnableBigGunsSkill` (off by default) | the same actor value's flags and description | With the fixes row and JIP's switch on, at JIP's deferred start Big Guns becomes a skill like Energy Weapons (flags `0x410`, the skill flag and the creature-combat-skill flag that Energy Weapons has, where the game gives Big Guns only `0x2000`) and its description is JIP's text ("The Big Guns skill determines your combat effectiveness with all oversized weapons such as the Fat Man, Missile Launcher, Flamer, Minigun, Gatling Laser, etc."), through JIP's description override (O3) | 3.9 GB-6 |

#### GC: Hit damage, detection, combat formulas

Fixes (with JIP installed and the row `NV_JIP_GAME_PATCHES` on): equipping no longer gives the un-equip notice (`0x8ADED0`) of the
worn item it replaces (`0x88DCDC`); a change of life state is saved with the actor, so the dead do not load
standing in their bind pose (`0x8A19CF`); kill challenges no longer count teammates, actors JIP flags
(`+0x143` bit 7) or essential ones (`0x89DC0E`); a hit's weapon effects come from the projectile's own
weapon (`0x8C227F`); while
the game's impact data replacements are in use, a weapon's impact effect they do not replace is kept
instead of being dropped (no impact effect at all) (`0058e9d0`); the blood
on a hit comes from the weapon that made the hit, not the attacker's current weapon (`0x88EBAA`); the wear
a shot puts on a weapon is the weapon's own value when it has one, and the ammo's effects on that wear come
from the ammo the actor has equipped (`00646260`); with `bFO3WpnDegradation` weapons wear as in Fallout 3,
scaled by the weapon's skill (Guns 0.15, Energy Weapons 0.2, Melee and Unarmed 0.25, Big Guns and
Explosives 0.3) and by its attack damage; with `bCreatureSpreadFix` creatures shoot with the aimed (iron
sights) spread, and other actors count as aiming only while in high process (`0x8B0FBF`).

JIP's hit damage (with the row on and JIP's switch `bIgnoreDTDRFix`, on by default; `009b5a30`): a hit's
damage threshold and resistance come from the target's actor values; the ammo actually fired changes the
fatigue damage, resistance, threshold and damage with its effects; an actor blocking the hit adds its block
skill bonus to the threshold; the damage perks count for the player, teammates and, with `uNPCPerks`, other
actors; split-beam shots share the threshold between their beams; automatic melee weapons lose a share of
their damage instead of the whole threshold; the minimum damage, the hit markers and a companion's
complaint follow JIP's rules; the player's armour takes damage; the weapon's damage-type resistance counts
unless the ammo ignores it; in V.A.T.S. the player takes `fVATSPlayerDamageMult` of every damage. A hit
whose limb is chosen afterwards has its damage worked out when the limb is set, and a hit on limb 0xE
moves its damage to the limb (`0x9B6E81`). Unlike JIP, which keeps that waiting hit in one value for every
thread, each game thread keeps its own, so two hits worked out at the same time on two threads can no
longer swap their damage rules (in JIP one of them could then skip the target's armour entirely). With `bLocalizedDTDR` the armour worn on the hit body part
decides the threshold and resistance, weaker below half condition. Ammo with a script runs it on the
actor hit, from the ammo that was fired rather than the weapon's current ammo (`0x89ABDC`).

Built as part of JIP (in every preset once JIP answers "installed", not under the row): the player's
killer is kept when the player dies (`0x89E790`, `0x89F351`; read by `GetKiller`) and cleared before a
load; a hit that takes the minimum damage is marked armour-penetrated (`0x9B6335`, read by
`GetArmourPenetrated`; the damage itself is the original's, so with the row off only the mark is added);
with the row off a player with JIP installed gets these and nothing else of this group's fixes.
JIP's detection patch (it answers as the original until a JIP command asks) (`008a0d10` at `0x8A0DAB`,
`0x8A1291`, `0x8A131D`, `0x8A147C`), so an actor given a forced detection value
(`ForceActorDetectionValue`) or the detection fix (`ToggleDetectionFix`) is no longer treated as the
player's teammate when others detect it, and with the detection fix its level word is the player's.
Also JIP's own, in whenever JIP is installed: a weapon's condition cuts its damage by JIP's formula, the
original's curve worked out in single precision and kept between 0 and 1, with the factor a script may
change (`SetConditionDamagePenalty`, 0.67 as in the original; `00646d00`); an armour's damage threshold and
resistance shrink below half condition by JIP's formula, the original's unless a script changes the factor
(`SetArmorConditionPenalty`, 1.0; `00646360`); the damage a hit does to the armour worn is at most the
armour's full condition times `SetDamageToArmorMaxPercent`'s share (1.0 unless a script lowers it; kept in
JIP's co-save), and goes through the player's armour damage call for every actor, as JIP calls it (so god
mode spares NPCs' armour too) (`0x89D2FF`); with `ToggleNoMovementCombat` on, actors in combat with the player
keep their combat going while a script has the player's movement controls disabled (the original holds
their combat update back then; `0x8A04B2`). Their commands
(`Get`/`SetConditionDamagePenalty`, `SetArmorConditionPenalty`, `SetDamageToArmorMaxPercent`,
`ToggleNoMovementCombat`) are built with them.

#### GD: Projectiles, explosions, combat AI, packages

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (none; `InitProjectileSetAmmoHook` in `InitGamePatches`) | `009bbef0` (`0x9BC241`: the projectile's launch constructor, its projectile count, damage division and split-beam scale) | With the fixes row on, a weapon's damage is split by JIP's own projectile count: the loaded ammo's projectiles per shot times the weapon's ammo use when the ammo sets one, else the weapon's count, plus the split-beam mod's value when that mod is on (the original counts through `GetNumProjectiles`), and split-beam damage is scaled by 1.3 before the division instead of after. The ammo, the split-beam flag and the count are kept in the projectile (in its own unused bytes, as JIP keeps them) for JIP's hit-damage formula and ammo impact scripts (group GC's O1, G119). With JIP installed and the row off, the original's count and damage, nothing recorded. Differences from JIP: a projectile loaded from a save reads "no ammo" (the port's memory starts zeroed; on the original's heap JIP reads leftover bytes there) | 3.9-GD |
| (none; 5-byte writes in `InitGamePatches`) | `00475b20` (`0x47667D`) and the projectile's explosion (`0x9C35F7`): the explosion's source | With the fixes row on, an explosion a projectile makes (its own explosion, or its destruction data when it is destroyed) has the projectile as its source instead of the shooter, so the explosion reads the shooter and the weapon from the projectile (G27) | 3.9-GD |
| (none; 53 bytes in `InitGamePatches`) | `009ac9c0` (`0x9ACA23`: the explosion factory, a projectile source) | With the fixes row on, perks that adjust explosion radius ("adjust explosion radius" entry point) work for NPCs too, with the projectile's weapon; the original applies them only to the player (G30) | 3.9-GD |
| (none; `PackageSetRunHook`) | `008daa20` (`0x8DAA6F`: the move mode's run tests) | With the fixes row on, an AI package with JIP's Always Walk flag makes the actor walk even in combat or when a script forced it to run (`SetForceRun`); Always Run, combat and forced running still make it run otherwise (G62). The flag is set only by mods that use it | 3.9-GD |
| (none; `ReactionCooldownCheckHook`) | `009d0a30` (`0x9D10F3`: ranged combat's reaction line) | With the fixes row on, NPCs' combat reaction lines while shooting wait the game's cooldown setting in real seconds since the last such line of anyone, instead of the combat state's own timer (G91) | 3.9-GD |
| (none; `IsValidAITargetHook`) | `009f5070` (`0x9F50C4`: the sandbox target scan) | With the fixes row on, sandboxing NPCs also skip a reference a script is about to disable when choosing something to use, sit on or eat (the original already skips disabled and deleted ones) (G92) | 3.9-GD |
| (none; 21 bytes in `InitGamePatches`) | `009ee0a0` (`0x9EE367`: a dialogue package's speaker) | With the fixes row on, a dialogue package's speaker in life state 1 (dying) or 6 keeps its line; only a dead speaker (life state 2) ends it (G102) | 3.9-GD |
| `bProjImpactDmgFix` (on by default) | `009b7cc0` (`0x9B7E14`: a missile's flags) | With the fixes row on and the switch on, a missile gets the flag "the weapon's damage is not applied again on impact" (0x8000) only when its projectile record also has flag 0x100; the original sets it whenever its own test (`009a7f80` on the record, or VATS in state 4) says so, so impact damage is applied once as JIP intends (O4) | 3.9-GD |
| (none; `DeathResponseFixHook`) | `009839b0` (`0x984156`: a combat line's speaker) | With the fixes row on, an NPC's death response (a combat line said when it dies) with no combat group behind it is spoken by its nearest living ally within 1024 units (alive, not talking, not in a conversation package) instead of the dying NPC itself; with no such ally the original's line is said (G101). Difference: the distance uses the processor's own reciprocal square root as JIP's code does (on processors other than x86-64, the exact one) | 3.9-GD |
| (none; `MineExplodeChanceHook`) | `009c39e0` (`0x9C3BD6`: a mine's trigger test) | With the fixes row on, a mine that reacts to an NPC in range rolls the "adjust mine explode chance" perk entry point for that NPC (out of 100, as for the player) instead of always going off; a failed roll goes on to the next NPC (G127) | 3.9-GD |

Built as part of JIP (in every preset once JIP answers "installed", not under the row), group GD:
the backup package's move-away distance is JIP's variable (`009ed380` at `0x9ED3F8`, `009ed4b0` at
`0x9ED528`; 300, the original's, until JIP's `MoveAwayFrom` sets it)
(G42); while JIP's hit effects are off (`ToggleImmortalMode 2` or `ToggleHitEffects 0`), an
explosion in the player's face shows no image space (`009acd60` at `0x9ACEC6`) and explosions shake
no screen (`0x9AD2C5`) (G124, G125). With the hit effects on (the default) the original's. Every
combat controller is made 4 bytes bigger to hold JIP's excluded combat actions for its actor
(`00670b90` at `0x670C30`; `00992110`, `009922b0`, `009923d0` at `0x9921C2`, `0x992352`,
`0x992416`; its constructor `0097d3a0` clears them at `0x97D55F` and copies the actor's at
`0x97D71F`), and the combat planner never picks an excluded action (`009950c0` at `0x9951B3`)
(H16). Only JIP's `SetExcludedCombatActions` excludes actions, so until a script uses it NPCs fight
as in the original; the actors' list is emptied before each load, as JIP does.

#### GE: Actors: movement, life, NPC perks

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (none; 26 bytes in `InitGamePatches`) | `008ab3a0` (`0x8AB6D9`: the actor's save-game load, its two calls that clear bits of the flag word `+0x140`) | An NPC (not a creature) a script made essential (the reference's own essential bit, set by the exe's `SetActorRefEssential`, `005dfdab`) stays essential across a save and load (the original clears that bit on every load), with the fixes row on. For a creature this needs G04 (next row): the creature's load (`008d4ff0`) clears the whole flag word right after this routine, and G04 skips that clear with the fixes row on. JIP's own per-actor flags (combat disabled, forced detection values and the others its commands set) start clear on every load whenever JIP is installed. With JIP installed and the row off a player gets both: JIP's two flag bytes cleared AND the original's two calls run, so a script's essential flag is still lost on load; real JIP never produces this mix (its 26 bytes always replace the calls) | 3.9-GE |
| "Don't reset Actor::actorFlags for creatures, upon LoadGame" | `008d4ff0` (`0x8D5003`) | A creature keeps its loaded flag word after a save is loaded (the original clears it all after the actor's load), so a script's essential bit and the other flags survive on creatures too | 3.9-GE |
| "AI Z fix" (credits Stewie) | `006b0f40` (`0x6B10A3`), `00881860` (`0x881A9C`), `009e6900` (`0x9E6A82`) | Three places where the AI flattened a direction to the ground plane before measuring it keep its height: path smoothing from inside a target circle, the move toward a navmesh point, and the "actor in the way" test of path avoidance, so actors keep their height while pathing | 3.9-GE |
| "Fix SetLevel XP" | `008d5300` (`0x8D535F`) | `SetLevel` sets the player's experience from the experience table entry of the level given, where the original reads the entry of the level below it | 3.9-GE |
| "Cap Agility for calculating reload & equip speeds" | `008c17c0` (`0x8C17D9`), `008c1940` (`0x8C1959`) | Reload and weapon-equip speeds use Agility as the game's actor value clamp caps it (`ClampActorValue`), so Agility raised past its limit by effects no longer speeds them up further | 3.9-GE |
| (InitRagdollControllerHook) | `00930c70` (`0x931384`) | The player's ragdoll is not built again when Havok is set up again on the same body (the original builds it each time) | 3.9-GE |
| (IsActorEssentialHook; JIP's own) | `0087f3d0` (`0x87F427`) | A teammate JIP's `ToggleTeammateKillable` marked can be killed outside hardcore mode (whenever JIP is installed; nothing changes until the command is used) | 3.9-GE |
| `bVoiceModulationFix` (on by default) | `009344d0` (`0x934AC8`); `0x578E16` and `0x7974CC` (seams in groups GH2 and GB) | Helmeted characters' voice modulation follows the character: the dialogue sound is made with the sound flag 0x80000 unless the speaker's base form has its flag 0x2000 (the original never sets 0x80000), and the two other voice sound places always add it, as JIP's switch does. The third place is the Pip-Boy's recorded-note playback (`0x7974CC`, group GB's seam in the map menu's conversation notes): their voice lines get 0x80105 where the original uses 0x105 | 3.9-GE |
| `uNPCPerks` (off by default; 1 turns it on, 2 also gives starting perks; switched on as the game reaches its main menu, as JIP does) | the `Character` and `Creature` vtable slots `0x1086F04`, `0x1086F08`, `0x1086F0C`, `0x1086F18` and `0x1087544`, `0x1087548`, `0x108754C`, `0x1087558` (set a perk's rank, remove a perk, a perk's rank, an entry point's list; the game's are empty or answer 0); the player's slots `0x108AED4`, `0x108AED8` (`00963790`, `00963900`); `Actor::SetPlayerTeammate` `008bca90` (rewritten); `BGSEntryPoint::HandleEntryPoint` `005e58f0` (`0x5E592F`); the weapon damage per second `00645380` (`0x64570F`); `Actor::HitMe` `0089a760` (`0x89B455`; JIP's write at `0x89B50B` puts back bytes the game already has); `~Actor` `0087dcb0` (`0x87DE3F`); the NPC's 3D set up `00451ef0` (`0x45234E`, shared with `bNPCWeaponMods`); after a save loads and at a save (JIP's co-save) | With 1: NPCs keep perks of their own: a script's `AddPerk` on an NPC gives it the perk's rank (only ever raised), its abilities and the entry points NPCs can use (24 of the 74: JIP's table), which the game's entry point checks then find for that NPC; `RemovePerk` takes them off. A companion uses its own perks' entry points first and the player's companion perks (Animal Friend's and the like) where it has none of its own, where the game gave a companion only the player's companion perks; a companion perk's abilities are put on each companion as it joins or as the player gets the perk, and taken off as it leaves only when it has perks of its own (JIP's way). The player's perks are kept as JIP keeps them (a perk added goes first in the list, a removed one is freed). The weapon damage-per-second figure (a weapon's combat rating, and the figure the item and recipe menus show) always counts the holder's damage perks, where some of the game's callers leave them out, and the kill effect of entry point 0x2E looks at the killer's weapon instead of the player's, so NPC kills count too. With 2, an NPC (not a creature) also gets a random trait and, from level 3, random ranks of the playable perks of a minimum level up to one and a half times its own (a third of its level many, 10 from level 30) the first time its 3D is set up. The perks are saved in JIP's co-save for alive actors that are teammates, or do not respawn, or are loaded; an actor's perks go with it when it is deleted. Differences from JIP: with no trait in the load order JIP reads past its empty list, here no trait is given; the player's set and remove with no perk change nothing (the game's own test; JIP would crash) | 3.9-GE |

#### GP: Player character

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| "Ignore disabled MusicMarkers" | `00969930` (`0x9699C5`) | A disabled music marker no longer chooses the music played near it; a marker's position is read from the reference itself (`+0x30`) instead of through its position call | 3.9 GP |
| (G72, `BuildMusicMarkerListHook`) | `00947d80` (`0x947DD2`) | The player's music markers in a world space come from one list built when he enters that world space (JIP's cache, rebuilt only for another world space), sorted by their media location controller, instead of the world space's markers walked every time | 3.9 GP |
| (G105, `DamagePCFatigueMinFixHook`) | `0093b7a0` (`0x93B87F`) | Fatigue damage to the player stops at `fMinFatigue` (the change is cut so the value lands on it) | 3.9 GP |
| (H02, `GetVanityDisabledHook` and `ProcessHUDMainUI`; JIP's own) | `009445b0` (the player's look handling, `0x9459ED`: the vanity camera test) | While a script's `ToggleHUDCursor` has the cursor on over the HUD in game mode, the vanity camera stays off and JIP handles the mouse over the HUD each frame: the tile under the cursor gets the mouse-over (its sound), a press and release of the left button over it is a click (its sound and the HUD's click handler), a draggable tile can be dragged and a wheelable one gets the wheel. Without the command nothing changes | 3.9 GP |

Built as part of JIP (every preset, while JIP answers "installed"; not fix rows): G114 with O6
and the `ToggleHardcoreTracking` command (`00969c30` at `0x969C41`): with `bHardcoreNeedsFix` (on
by JIP's defaults, read only with the row on) the hardcore needs take their pending changes each
update and never go below 0; `ToggleHardcoreTracking 0` (kept in JIP's co-save) makes the hardcore
timers start again every update, so no needs build up. With JIP installed and the row off, the
update's state test is JIP's (the same answer) and only the co-save flag acts. G122 with the
`ToggleImmortalMode` command (the player's `MagicTarget` slot `0x108A9B4`): mode 2 makes the player
unhittable as god mode does (mode 1 keeps him at 1 health through JIP's PlayerMinHealth hook); with
JIP installed and no mode set, the god mode test reads the setting's byte itself (the exe answers 1
for any non-zero byte). The hit effects JIP also turns off in mode 2 are the hit effect patches'
(G123 to G125, built).

G38 and H09, JIP's "update 3D" on the player and on queued references. The player's first-person
model is copied from the model loader's cached load (`0094e1d0` at `0x94E4A1`; the eye height is no
longer read there, `0x94E5F6`), and JIP's own attach goes into the `Attach` slot of four queued
reference vtables (`0x1016BE0`, `0x1016D28`, `0x1016D70`, `0x1016DB8`): it reads the mark JIP's
`Update3D` sets, so `Update3D` on the player rebuilds both views, the weapon and the head, and on
another reference resets its fade.

A player with JIP installed gets these whatever `NV_JIP_GAME_PATCHES` says (they are JIP's own, not
fixes), also when no script ever calls `Update3D`: for the three references' and the player's queued
loads, a cell counts as loaded when its state byte (`+0x26`) is 2 or more, where the exe asks
`TES::IsCellLoaded`; the load's "critical" count is lowered unless the reference's vtable slot
`+0x100` is the game's shared `return true` (the exe calls that slot); and the player's eye height
(`+0x698`) is no longer read from the first-person camera node when his 3D loads, for every player.
The port differs from JIP on purpose in three places, each where JIP would stop the game or break a
lock: a first-person model missing from the loader's cache is loaded as the exe does (JIP reads a
null model), and the cell lock JIP's attach takes is let go exactly once and only by the reference
that took it, the cell it took (JIP also lets go a lock it never took for a reference flagged
`0x800`/`0x20`, and lets go the lock of the cell read again after the load).

JIP's point lights are added to the 3D after the fade (group GL's light hooks flag the nodes: see
GL below). With H08 the attach also puts JIP's inserted nodes and models into a reloaded 3D: when a
reference or its base form has entries from `InsertNode` or `AttachModel`, they go into its 3D (and the
player's first-person node too). After the fade, a reference marked by `ToggleObjectCollision` has its collision turned off again in
the new 3D, as JIP's attach does.

#### GH1: Extra data and inventory stacks

Fixes (in with the row `NV_JIP_GAME_PATCHES` while JIP is installed; PLAN-3.9 G46, G79, G50, G61, G75, G76):

| Fix | What a player gets | Where |
|---|---|---|
| G46 invisible stacks | Items no stack showed appear in the inventory: an owner extra no longer splits a stack off at once, and JIP's one iterator hands out, after the game's passes, the count left of each form | `CompareListForContainer` (`0x41271E`), the fast iteration's start (`0x4CA200`), next (`0x4CAFA3`) and destructor (`0x4BF630`) |
| G79 weapon mods | A weapon's mods are read null-safely, from the list of the reference that dropped it when there is one | `GetModSlots` (`0x4BD820`), `HasModEffectActive_ov2` (`0x4BDA70`) |
| G50 items' health | A container's items get the health JIP's way: clamped below 1, only armour and weapons below type 10 keep one | `00482090` (rewritten) |
| G61 temporary forms | A temporary reference (mod index 0xFF) is never taken as persistent when picked up or pointed at | the three calls of `GetRefPersists` (`0x41C833`, `0x4C232C`, `0x4C273A`) |
| G75, G76 hotkeys | A hotkeyed item given to the player, or picked up, loses its hotkey when the player already uses that key; a hotkey moves with its stack | `004c37d0` (`0x4C3976`), `00953ff0` (`0x95400F`, group GP's translation), `CopyListForReference` (`0x412675`) |

Deliberate differences: the iterator's destructor answers `this` (JIP leaves EAX as it was); an owner whose
base form has no container gives the iterator no container copy (JIP would copy from a null container).

Part of JIP in every preset (not a fix, so not in the row): the ExtraJIP framework
(PLAN-3.9 G44, "For ExtraJIP framework"), the place JIP keeps `SetRefExtraData`'s data. JIP takes the extra
data type `0x27` (`ExtraTimeLeft`, which the game never makes) for a key into its own data (the co-save's
`JPED` record): such an extra goes to the head of its list (`0040f980`), keeps its item out of the
container's default stack (`0041d030`, `IsExtraDefaultforContainer`), is compared by its data and, when
destroyed, drops its data unless the data names a reference that is no longer loaded while the save holds
changes of it (JIP's condition; the two slots of its vtable `010158FC`), is copied or moved with its stack (`AddExtraCopy`)
and saved and loaded as its key (`SaveGame_ov2`, `LoadGame_ov2`). What a player with JIP installed gets,
whatever the fix row says (JIP's own patch, kept as JIP does it): the pick-up function (`004c1c90`) takes
an item's count from its own count extra, and a picked-up stack of two or more gets a count extra on its new
list, so a merged stack of two or more keeps a list holding only its count (the game alone drops that empty
list). With JIP not installed nothing of this is in.
JIP's G41 (three more bytes cleared in a new extra data list) is not built: the port keeps JIP's word of a
list in records of its own.

#### GH2: References, models, cells, ash piles

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (none; `SafeWrite16(0x54E421, 0x1EEB)` and `WriteRelJump(0x54E4E1, ClearAshPilesHook)` in `InitGamePatches`, no INI setting) | the cell's reset walk `0054df30` (run when a cell is attached; it is the game's respawn of a cell whose reset time has passed): `0x54E421` (a deleted actor's ash pile) and `0x54E4E1` (the type branches for references that are neither actors nor containers) | GAINS: an ash pile (the two vanilla piles and any activator `MarkActivatorAshPile` marked) is deleted when the reset walk reaches it, unless the actor it came from has flag `0x400` on its base; the actor loses its link to the pile. A dead actor deleted by the reset no longer takes its ash pile with it there (the pile goes when the walk reaches it, if it is in the walked cell). JIP's jump also passes over the exe's two other branches there: a reference whose base is a `FLOR` record (form type 0x26) made harvestable again, and a picked-up placed `INGR` reference (type 0x1D, not persistent) brought back. The game's own data has none: `FalloutNV.esm`, the four story add-ons, Gun Runners' Arsenal and the four packs hold 0 `FLOR` records and 0 placed references to an `INGR` (New Vegas's plants are activators with scripts), so nothing in the game changes; only a mod that adds `FLOR` records or places `INGR` references sees those stop respawning, the same as with real JIP. Containers still refill and actors still respawn. With JIP installed and the row off, the exe's walk runs unchanged | 3.9 GH2-2 |
| "Make TESObjectREFR::GetActivationIsCrime return 0 for unlocked teleport doors linked to public cells" (`WriteRelJump(0x579942, 0x579AB7)` in `InitGamePatches`) | `00579690` (whether activating a reference is stealing), the end of its door branch (`0x579942`) | A door is judged by its own rules only: locked doors the player may not open, and doors into a cell with an owner the player does not belong to. The general "an owned object the player does not own" test after them no longer applies to doors, so using an owned but unlocked door into a public cell (a shop's front door, say) is no longer counted as a crime. With the row off, the exe's two tests run as before | 3.9 GH2-3 |
| (none; `WriteRelJump(0x5674D5, SetScaleHook)` and `SafeWrite16(0x567709, 0x15EB)`) | `SetScale` `00567490`: `0x5674D5` (the rounding and clamps) and `0x567709` (the text block's release) | `SetScale` keeps the scale as given, clamped to about 0.0001 .. 100 (the original rounds it to two decimals through a text buffer and clamps it to 0.01 .. 10). A NaN scale becomes the lower bound. Scripts and mods that set small or large scales see them take effect | 3.9 GH2-3 |
| (none; `WriteRelCall(0x571F65 / 0x571FDF, ClearWeaponNodeHook)`) | `RemoveWeapon` `00571b50`: the held weapon node (`0x571F65`) and the "Weapon" child (`0x571FDF`) | When an actor's weapon is taken out of its 3D, the weapon node's children are detached (last to first; a child with the top bit of its flags set stays), in place of the original's release of the node's attached effects. Nothing left of the old weapon stays on the node when the next one is drawn | 3.9 GH2-3 |
| (none; `WriteRelJump(0x454576, CloudsFixHook)`) | leaving an interior, `00454450` (`0x454576`) | The interior cell is cleared as in the original, and at the next main loop the sky's transition weather is cleared (JIP's `EndWeatherTransition`, one call), so coming out of a building the sky shows the current weather at once instead of fading from the weather left when the player went in | 3.9 GH2-3 |
| (none; `SafeWrite32(0x4E4000, 0x00401F0F)` and `WriteRelCall(0x4E400E, UpdateWaterTexturesHook)`) | the water forms' update `004e3d60`: the "already updated this frame" lookup (`0x4E400E`) | The lookup is JIP's: the value the map keeps for the water form (always 1 when present, as the game stores it, so the same answer) unless the renderer's byte at `0x11F91C5` is set, which skips the noise texture update. The game only ever clears that byte, so in practice the water looks as in the original; a map with no buckets answers "not updated" (JIP would crash dividing by zero) | 3.9 GH2-3 |
| "Credits to carxt for tracing the weapon backpack bug" (`WriteRelJump(0x4AB400, SetWeaponSlotHook)`, `WriteRelJump(0x6061D9, InitWornObjectHook)`, `WriteRelJump(0x5719ED, PickWeaponModelHook)`) | `BipedAnim::SetWeaponSlot` `004ab400` (rewritten), `TESNPC::InitWornObject` `006061b0` (`0x6061D9`), `00571760` (`0x5719ED`) | NPCs show the modded model of the weapon they hold (a scope, an extended magazine, ...): the weapon slot takes the mod flags of the NPC's weapon entry when the NPC's 3D is built and when it draws the weapon, and the model is chosen by those flags (the third-person modded model when it has a path, the first-person object for the player and for type 8 weapons with a mod). With the row off, NPCs show the plain weapon model as in the original | 3.9 GH2-4 |
| `bNPCWeaponMods` (off by default; with `uWMChancePerLevel`, `uWMChanceMin`, `uWMChanceMax`, each non-zero) | the NPC's 3D set up `00451ef0` (`0x45234E`, the place `uNPCPerks` shares), the cell's reset walk `0054df30` (`0x54E2A4`), and after a save loads (JIP's `DoLoadGameHousekeeping`) | When an NPC (high or middle-high AI level, alive, not a teammate, not while a save loads) is first loaded, the weapon it holds may get weapon mods: the chance is its level times `uWMChancePerLevel`, held between `uWMChanceMin` and `uWMChanceMax` (percent); the mods its weapon record allows are drawn in a random order of three, each further mod with half the chance. Once dealt, an NPC is not dealt again until its cell respawns. After a save loads, the NPCs in the process manager's high-actor list not dealt yet are dealt the same way (here, as in JIP, whatever their AI level or life state; while the save loads the 3D step passes them over), and the player is marked so it is never dealt. The game's random numbers are drawn as JIP draws them | 3.9 GH2-4 |

Part of JIP in every preset (not the row above), while JIP answers "installed":
- `DestroyRefrHook` (`0055a430`, `0x55A488`): a destroyed reference lets go of its `SetRefName`
  name and `SetRefrModelPath` model (with their hooks' users) and, when it was made in the game and
  the save holds nothing of it, its aux variables.
- "Recognize custom ashpile activators" (G06, eight places: `0x56A30A`, `0x573194`, `0x573FE8`,
  `0x57445B`, `0x576AF0`, `0x624958`, and groups GA's `0x77765A` and GP's `0x95F7FE`): where the
  exe compares a reference's base with the ash and goo pile forms it tests JIP's ash pile bit on the
  base instead; the two vanilla piles get the bit when the game starts (`DeferredInit`), so with no
  script marking anything nothing changes for a player. A reference with no base answers "not a
  pile" (JIP would read a bad address). All eight places are asked; the HUD's (`0x77765A`, in
  `SetInfoForRef`'s action text) shows a marked activator's prompt as the ash pile's "Search".
- `AttachAshPileHook` (G73, the death ash pile command `005db870`, its seam at `0x5DBCFD`): the
  pile a death leaves is `AttachAshPileEx`'s form once when a script set one, else the exe's
  choice.
- `LoadBip01SlotHook` and `LoadWeaponSlotHook` (H10, JIP's own, `0x4ACCF1` in `LoadBipedParts` and
  `0x4AF0DE` in `LoadAndAttachAddOn`): a worn or held model whose form has entries from `InsertNode` or
  `AttachModel` gets them, and its lights tagged in the mesh are listed. A loaded biped part's node is
  named `"<slot name> <form id>"` as JIP names it (the game's name adds the form's name), for everyone
  with JIP installed; an add-on's rotation and translation are reset as the game resets them.
  Difference from JIP: an `InsertNode` or `AttachModel` asked from a script thread to change the 3D
  now runs at the next main loop only while the asked form is still the one its id names, and is
  dropped otherwise (the form gone, or a reference rebuilt elsewhere by a load in between, such as a
  reference made in game whose id a new one reuses); JIP keeps the form's pointer across a load in
  between, which could then point at a freed or reused reference.
- `BipedSlotVisibilityHook` (H15, JIP's own, `0x4AC645` in `BipedAnim::LoadBipedParts`): in first
  person a slot's part loads when its bit is set in JIP's mask, slots 2 to 6 at the start (the game's
  own test, so nothing changes until a script calls `ToggleBipedSlotVisibility`, which shows or hides
  a slot's part in first person).
- `SetRefrPositionHook` (H13, JIP's own, `0x575A7F` in `SetLocationOnReference`): while a script's
  `SynchronizePosition` keeps a reference, every position the game gives the player is that reference's
  named node (plus the command's height offset), in the same cell or world space, with the node's heading
  when asked; ending the synchronization puts the player at the node's last place. Without the command
  nothing changes.

#### GF: Forms and records

Fixes (with JIP installed and the row `NV_JIP_GAME_PATCHES` on): grass grows in the outer ring of the 5 by 5
cells around the player too (the original leaves the outer cells bare, so grass now reaches farther; it still
stops at the grass distance setting) (`0x57D3B9`); the player's shell casings in first person stay as long
as everyone else's (the original cuts their lifetime to at most 2 seconds) (`0x5251A3`);
firing a thrown or placed weapon (types 11 to 13) by an actor with no AI process no longer crashes (the
original calls the missing process) (`0x5248EF`); an armour's icon in the menus follows the player's sex,
with the female icon when the armour has one (the original follows the sex of the owner the menu passes,
and shows the male icon when it passes none) (`0x48E761`); a companion perk's effect that targets the
player is added to the player once, not once per companion (`0x5EB79B`); a place's music that depends
on a faction picks its enemy, ally or friend music by that faction's combat reaction to the player (the
original reads the reaction's modifier number instead) (`0x5956BC`); an armour's sounds named in a
plugin are found through the plugin's own master list (the original looks the ids up as written, so a
plugin's armour can get no sound or the wrong one) (`0x512F3D`, `0x512FAF`); an archive that has a file
of the same name ending in `.override` in `Data` (for example `Data\MyMod - Main.override` beside
`MyMod - Main.bsa`) is loaded as an override: the same files in the archives opened before it are
dropped from those, so its copies are the ones used (`0x463855`); a reference in a cell that carries
form flag `0x400000` is not recorded as moved, so its position is not kept in the save (from the end of
the start-up on, `0x102F5A4`).

Built as part of JIP (in every preset once JIP answers "installed", not under the row), needed by the
built `GetSkeletonModel`, `SetNPCSkeletonModel` and `SetCRESkeletonModel`: an NPC's skeleton is the NPC's
own model path when `SetNPCSkeletonModel` set one, else `sNPCModelMale` (`00601c30`; JIP's sex test reads
the form type, so it never picks `sNPCModelFemale`: with FalloutNV.esm, which sets `sNPCModelFemale` to the
male skeleton, a player sees the original's skeletons), and an NPC record's model path is no longer stored
when it loads (`0x104A1BC`, the original ignores it for NPCs anyway). With the row off a player with JIP
installed gets these two and nothing else of this group.

Also built as part of JIP (D02, JIP's `PostLoad` and `DeferredInit`): the game's start-up refresh of the
process lists' time (the calendar's hour and date copied into the AI's globals, `00970d50`) is taken out of
the start-up (`0x86B1EE`) and made once at JIP's deferred start instead, after the data and the main menu
are up, as with JIP (before this, the port made it twice: at start-up and at JIP's deferred start).

Also built as part of JIP (G48, `004f15a0`): setting a form's type clears JIP's own flag bytes beside it, and
for an NPC or creature reference JIP's actor flag bytes too. The game never sets those bytes when it makes a
form, so without this a new NPC made in memory that held something else could start with leftover JIP flags
(for example one that will not fight, or runs everywhere); with JIP installed every new form now starts clean,
as with JIP.

Also fixes (the row on): a reference made in the game that carries form flag `0x400000` (and a projectile
that says so itself) is not written to the save as an unloaded form, and a reference keeps that flag from the
save when it loads (`0x484E03`, `0x8497CD`); the save's form id map (`0x846FFB`) and its map of changed forms
(`0x845558`) get 0x7D63 buckets instead of 0x13AF: fewer collisions with many forms. The form id map's count
changes nothing in the save; the changes map's changes only the order the changed forms are written in (the
records are the same and a save loads either way: `crates/engine/tests/save_changes_map.rs`). With lStewieAl's
Tweaks' row S1016.845558 on, its 10,037 buckets win at `0x845558`. A global variable
whose form flags have bit 0x40 (the record's "Constant" flag, as xEdit names it) is not read again from a
record once it has that flag (`0x5A64D7`).

Also built as part of JIP (every preset while JIP answers "installed"): a plugin file keeps its name's hash at
`+0x120` when it opens (JIP's mod lookups read it; `0x470D56`), and JIP's `hasModLog` byte of the file record
starts clear when the record is made (`0x47079D`), so the built `ModLogPrint` starts each mod's log afresh in a
session instead of sometimes appending to the last one. `TESObject::IsMarker` (`0050f9e0`) answers by JIP's
set of ids (the 15 default marker objects by their ids, and 0x64..0x77): the same answers as the original for
every form except one of a type above idle marker (0x30) with an id 0x64..0x77, which is no longer a marker
(JIP's `SetInternalMarker` edits the set).

Also built as part of JIP: the companion wheel (G54: the teammate test before it at `0x5FA977`,
`0x5FB122` and `0x607C8E`) does not open for an actor whose wheel `SetWheelDisabled` turned off; and
JIP's gun wobble (H19, `0x524014` in the firing code): a shooter's spread gets its high process's aim
value and, unless `ToggleNoGunWobble` marked the actor, its stat 2 times `fNPCMaxGunWobbleAngle` in
radians, as the original adds them (the sum rounded once where the original rounds after each step;
an actor with no high process keeps the spread as it is, where the original asks the lower process
too).

#### GS: Script engine

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (`DeferredInit`: `eventCmdInfos[1].execute = Hook_MenuMode_Execute; eventCmdInfos[0xE].execute = 0x5D4A40`) | the block-type records `0x0118E2F0` [1] (`MenuMode`, the exe's `MenuModeFunction` `005c4240`) and [0xE] ("Unused2", no handler), read by `005e1550` | `Begin MenuMode N` takes JIP's modes 0 to 4 (menu mode, the Pip-Boy, a menu open, the console, the loading screens) and any menu's id, as JIP's `MenuMode` command; a block of type 0xE no longer fails its line (its handler answers true and its body is skipped). Under `NV_JIP_VANILLA_CMDS` (the same switch and handler as the `MenuMode` command), not the game-patch row. Deliberate difference: both block handlers clear the block's result first. JIP's `MenuMode` handler sets the result only when the mode is up and JIP's 0xE handler (the exe's `005d4a40`, `mov al, 1`) never sets it; in JIP the "result = 0" patch above always clears it first, but here the game-patch row can be off, where the exe leaves whatever the stack held and the block would run or not by chance. With that row on nothing differs from JIP | 3.9 GS-1 |
| `bNoFailedScriptLocks` (`SetOptionalPatch(7)`: three `SafeWrite16` jumps) | `005e0d20` (`0x5E0FBE`, a line that fails), `005e1550` (`0x5E1A23`, a set with an expression error; `0x5E1F0B`, a condition with an expression error) | A script whose line fails (the error is still reported) keeps running on later frames; the game sets its data length to 0 there, so it never runs again until the game is restarted. On with the row and JIP's default switch | 3.9 GS-2 |
| `bDoublePrecision` (`SetOptionalPatch(8)`: `DoOperatorHook`) | `00593db0` (`CExpression::Eval`, `0x593FBC`: its operator switch) | Script maths as JIP does it: when either side is a decimal number, both are worked in full double precision; `<`, `<=` and `==` are true when a side is not a number, `>`, `>=` and `!=` false; `&&` and `||` count -0.0 as true; dividing by zero no longer stops the script with an error: whole numbers keep the left side, and with a decimal the left side is kept whenever the divisor's top half is zero (so a very small divisor too); `%` always gives a whole number (decimals are cut first) and `x % 0` gives `x`. On with the row and JIP's default switch. Deliberate difference: where JIP's whole-number divide would stop the game (the smallest whole number divided by -1) the port wraps (the same number; remainder 0) | 3.9 GS-3 |
| (`InitGamePatches`: "Earn Steam achievements even if the console has been used") | `005d3b20` (`AddAchievement`, `0x5D3B69`) | A script's `AddAchievement` still awards the achievement after the console was used | 3.9 GS-3 |
| (`InitGamePatches`: `SafeWrite16(0x5E0DD1, 0x39EB)`) | `005e0d20` (`ScriptRunner::Run`, `0x5E0DD1`: a busy runner's names and log) | A script told to run while its runner is still running another runs nothing, as before, but no longer reads both scripts' names for the script log's "Nested call to ScriptRunner::Run" line, which is then never written (the game's own log function is empty; xNVSE's and YUP's script logs could show it). Faster in that case; nothing else changes | 3.9 G24 |
| (`InitGamePatches`: "PlaySound3D") | `005c22f0` (`PlaySound3D`, `0x5C240D`) | `PlaySound3D` sounds follow the reference's own model (for the player, the third-person body even in first person). Deliberate difference: a reference with no loaded model data keeps the game's choice, where JIP would crash | 3.9 GS-3 |
| (`InitGamePatches`: `TerminalGetLockedHook`) | `0059d010` (`GetLocked`, `0x59D0B3`: the terminal's unlocked test) | `GetLocked` on a terminal also reads the reference's terminal state: a terminal marked locked-out with the value 0x80 answers unlocked | 3.9 GS-3 |
| (`InitGamePatches`: 24 bytes at `0x59E034`) | `0059dfe0` (`IsCurrentFurnitureObj`, `0x59E034`) | `IsCurrentFurnitureObj` on an actor with no AI process answers 0 instead of crashing the game | 3.9 GS-3 |
| (`InitGamePatches`: `WriteRelJump(0x5D2860, GetHitIMODHook)`; JIP's own: the same as the game until JIP's hit effects are off) | `005d2860` (`TESImageSpaceModifier::GetGetHit`, replaced) | The "get hit" screen effect is turned off while JIP's hit effects are off (`ToggleImmortalMode 2` today; `ToggleHitEffects` when it is built). With JIP installed and nothing turned off, the same effect as the game's (looked up by its form id each time, the game's cache not used) | 3.9 GS-3 |
| (`InitGamePatches`: `SafeWrite16(0x5B4DBC, 0x19EB)`) | `005b4be0` (`AddItem`, `0x5B4DBC`) | Items a script adds with `AddItem` all go through the game's item-condition step that the game gives only to weapons: with JIP's own version of that step (G50, GH1) armour and weapons, also those from leveled lists and form lists, arrive at the same 99.9% condition a plainly added weapon gets, and any other item is left at full condition | 3.9 GS-4 |
| (`InitGamePatches`: `WriteRelJump(0x5B54E7, RemoveMeHook)`) | `005b53d0` (`RemoveMe`, `0x5B54E7`: the menu refresh when the player gets the item, `00704af0`) | When a script's `RemoveMe` gives the player the item, the open item list (inventory, container, barter, recipe menu) is refreshed at the next main loop pass, through JIP's own refresh, instead of at once (G60) | 3.9 GS |
| (`DeferredInit`: "JIP Companions Command & Control.esp") | that plugin's main script (form `0xADE` in the plugin), its compiled data at `+0x29C` | With the plugin "JIP Companions Command & Control.esp" loaded, a known bug in its main script is patched once at start-up (a number in its compiled script, 139, becomes 255), as JIP does. Deliberate difference: a form there that is not a script, has no compiled data, or has data too short to hold that number is left alone, where JIP would crash or read past the data | 3.9 GS-4 |

#### GT: Fixed strings

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (`InitGamePatches`: `SafeWrite8(0xA5B630, 0xC3)`, `WriteRelJump(0xA5B690, GetNiFixedString)`, `WriteRelCall(0x878203, FreeUnusedNiFixedStrings)`) | `00a5b630` (the string table's making), `00a5b690` (make a fixed string), `00a5b460` (its clean-up, called only at `0x878203`: cell clean-ups, fast travel, `TestAllCells`) | The game's one-copy store of name strings (models, nodes, animations, settings) is JIP's pool: one hash lookup where the game walked a long bucket under a lock for every name a load makes, so loading is faster; names nothing uses any more are freed at the same clean-ups as the game's. As JIP, two different texts whose 32-bit hash is the same share the first one's string (rare). JohnnyGuitar NVSE replaces this pool with its own when it is loaded; that part of JohnnyGuitar is not built, so the port uses JIP's | 3.9 G43 |

#### GW: World, sky, sound, saves, start-up

Fixes (with JIP installed and the row `NV_JIP_GAME_PATCHES` on): the sun's glare uses the climate's glare
texture (the original loads the sun's own texture for both) (`0x63E705`); in the morning and the afternoon
the weather's high-noon image space weighs most near noon and the day one near sunrise and sunset (the
original has them the wrong way round, so the high-noon look peaked at the ends of the day) (`0x63F385`,
`0x63F3F7`); the wind speed is the weather's wind value times 1/255, or times the factor a mod sets with
`SetWindSpeedMult` (the original's own formula, with the factor fixed) (`0x63C4D6`, `0x63C52C`); any actor
firing a weapon with a silencer mod plays the silenced attack sound (the original checks only the player in
first person) (`0x83AD97`); a pending change of acoustic space (the echo and ambience of a place) is applied
once and cleared; one with no new space set is dropped (the original applied "no space" then, so a space
just set could be switched off the next frame and set again after) (`0x82D8CA`); an interior's map section starts with
JIP's "fully seen" word cleared, which only JIP's mini-map reads (`0x87A12A`). Differences from JIP: where
JIP would read address 0 (an actor's held weapon with no extra data) the silenced test answers "not
silenced"; JIP's store of a flags word in the attack sound code is left out, since the game sets that word
again before reading it.

Built as part of JIP (in every preset once JIP answers "installed"): `ForceClimate` forces a climate (none:
the force is lifted), which the sky takes in place of the one it is given at its next climate change
(`0x63C918`); `SetCurrentClimate` to another climate lifts it. `FireWeaponEx` makes an actor fire a weapon,
from a node of the actor named in the call when there is one; from its first use on, the shot's muzzle flash is
marked, and the next time the game asks for that actor's muzzle flash while it is off the mark is cleared and the
actor fires from its own node again (`008d9300`, the high process's muzzle flash getter, replaced; `0x9BAD76`, a
new muzzle flash starts with the mark cleared).

With JIP's `bGameDaysPassedFix` (on by default; `00867a40`, `GameTimeGlobals::Update` replaced): the game's
clock keeps the hour and the days passed in double precision between frames, so `GameDaysPassed` no longer
drifts away from the calendar over a long game (the original adds a tiny amount to a single-precision number
every frame). A script that moves the hour by more than 3 minutes (or the game marking the days stale) makes
the days be counted again from the hour; moving it back counts as the next day. Days, months and years roll
on by a fixed table (no leap years, as in the original). Differences from JIP: with no player loaded the
hardcore needs byte JIP sets is not written (JIP would write to a bad address), and a month number outside
0 to 11 is taken to have 31 days (JIP reads past its table).

Sound and music fixes (with the row): a sound form's frequency setting (its pitch up or down by a
percentage) is applied to the sound as it plays, and a script or the game that changes a sound's pitch
keeps that setting on top (`0x82D416`, the request to the audio thread; `0xAE5648`, the audio thread's
message 54, which the game ignores; `0xAEACAA`, a new sound's factor 1.0; `00af01e0` and `00af0290`,
the sound's frequency set and read, replaced: the result is rounded to the nearest whole frequency
where the game cut it, and setting it answers 0 as JIP's does). A region's music media sets from a
plugin are found through that plugin's masters (`0x4F49AB`, `0x4F49D2`; credited by JIP to lStewieAl
and TrueCourierSix); a location's music plays its media sets in a shuffled order with no repeat
until each has played (`00595560` replaced; the game drew at random and moved the pick to the end);
battle music never picks the set it played last (`004f4f90`, the region's `GetMediaSetBattle`,
replaced). A random sound from a folder picks among both its `.wav` and its `.ogg` files (`005e3630`,
the folder sound picker, replaced; the game took the `.ogg` files only when there were any, and kept a
pick from repeating). Differences from JIP: a sound map with no buckets or a request with no sound
form does nothing (JIP would divide by 0 or read a bad address); a location with no music list
picks nothing, as the game does (JIP would read address 0); JIP puts the folder picker in at its
deferred start-up, the port from the start.

`FalloutCustom.ini` (with the row; `0x86AC60`, before the game's launcher test at start-up): each
`setting=value` line of each `[section]` sets the game's INI setting `setting:section` (a `b` setting
takes 1 when the value starts with `1`, `i` and `u` whole numbers, `f` a decimal, `s` the text), so
players can override INI settings without editing the game's own files. The port reads the file as a
mod's file: from its own folder beside the saves (`nv-rs mod files`), else the game's folder; JIP reads
it from the game's settings folder in Documents, which the port never reads for mods. A setting name
longer than JIP's 255-character buffer is taken whole.

Seams for group GF's row G45 (saving: temporary forms are not written): `0x8497CD` (whether `UnloadForm` goes
on), `0x846FFB` and `0x845558` (the save's form id and changes maps' bucket counts). Until GF's handler is in,
those places run the game's code.

#### GL: Lights and magic effects

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (none; 26 bytes at `0x80ECA8` in `InitGamePatches`) | `LightEffect::AttachLight` `0080e970` (`0x80ECA8`) | With the fixes row on, a light effect (a spell's or a chem's glow) whose actor has no node to hang the light on skips attaching it, where the original calls through the missing node and crashes. When the node is there nothing changes, and the light itself (its colour, radius and position, everything the renderer is given) is set exactly as before (G66) | 3.9 GL-1 |
| (none; `GetEffectHiddenHook`) | `EffectItemList::BuildMenuString` `00406620` (`0x406720`) | With the fixes row on, the effect lists of items (the Pip-Boy's and the HUD's effect text) leave out effects marked hidden (setting flag 8) and effects with no setting, as well as the usage monitor the original already leaves out (G86) | 3.9 GL-1 |
| (none; `EffectSkillModifiers1Hook`, `EffectSkillModifiers2Hook`) | `BuildMenuString` (`0x4069D4`) and `MagicCaster::FindTargets` `00815d00` (`0x816519`) | With the fixes row on, an aid or food item's effect is scaled by the Medicine multiplier or, for an item that is not a medicine, by the Survival one, not by both (the original multiplies a medicine that is also food by both); detrimental effects (a negative value in the effect text, setting flag 4 when cast) are not scaled; the "recovered health" perks still apply to Health (when cast, for the player only, as in the original) (G67) | 3.9 GL-1 |
| (none; `EffectItemGetModifiedDuration`, `ModPositiveChemDurationHook`) | `StatsMenu::StatusDataList::Register` `007e0b20` (`0x7E0C1F`, with the port's hand-over of the list at `BuildMenuString`'s call, `0x40686D`), `MagicTarget::CheckAddEffect` `00823210` (`0x8236FD`) | With the fixes row on, the `ModifyPositiveChemDuration` perks (Chemist) lengthen only chems' (alchemy types 10 and 11) non-hostile effects when taken, where the original lengthens every non-hostile alchemy effect, and the effect text shows the lengthened duration, which the original never does (G107) | 3.9 GL-1 |
| (none; `SafeWrite32(addr, 0x110)` twelve times, 12 bytes at `0xA68D6B` in `InitJIPHooks`) | Every place a point light is made: `TESObjectLIGH::GenDynamic` `0050d810`, the Love Tester, S.P.E.C.I.A.L. book and race menus' lights, `FORenderedMenu::CreateMenuLight`, `LightEffect::AttachLight`, `MagicLight::Init`, `VATS::SetMode` (two), `NiPointLight`'s create function and `CreateClone`, `ShadowSceneNode`'s dynamic light `00b5cd00`; `NiDynamicEffect`'s member copy `00a68d40` | With JIP installed (every preset), every point light is 0x110 bytes instead of 0xFC, room for JIP's light data after the game's own, and a copied light keeps JIP's two light bytes. Nothing a player sees changes by itself (H03, H05) | 3.9 GL-2 |
| (none; `SafeWrite8(0x465488, 0xCC)` and `TESObjectLIGH`'s editor id slots; skipped by JIP when JohnnyGuitar is loaded, never the case in the port) | `TESDataHandler::CreateFormOfType` `00465110` (`0x465488`), `TESObjectLIGH`'s vtable `GetEditorID`/`SetEditorID` | With JIP installed, light forms keep their editor ids (the original throws them away): they are in the game's editor id map, so scripts and the light tags below find a light by its id (H04) | 3.9 GL-2 |
| (none; `LoadNifRetnNodeHook`) | `ModelLoader::LoadFile` `00447080` (`0x447155`) | With JIP installed, a model's point lights tagged with a `LIGH_EDID` string (a mod's mesh naming a light form's editor id; no mesh of the game has one) take that light form, once per model: when such a model's object is attached to the world its lights get the form's colour, radius and fade, are hidden when the form is "off by default", and are lit and animated as JIP's own lights (below) (H06, with H09's attach in GP) | 3.9 GL-2 |
| (none; `CreateObjectNodeHook`, made with H06) | `TESBoundObject::Clone3D` `0050ee50` (`0x50EF46`) | With JIP installed, a model holding such tagged lights is always copied for each placed object, never shared with the model cache, so every copy of a mod's lamp has lights of its own and each one is lit; with H08 also a model whose form or reference has entries from `InsertNode` or `AttachModel`, so each copy gets them (H06, H08) | 3.9 GL-2 |
| (none; `DestroyNiPointLightHook` in `NiPointLight`'s vtable) | `NiPointLight`'s deleting destructor (slot 0 of its vtable, `00a75c80`, shared with `NiDirectionalLight`, which keeps it) | With JIP installed, a point light gives back its 0x110 bytes; one of JIP's lights is given back by JIP's light list instead, once nothing holds it (H07) | 3.9 GL-2 |
| (none; `UpdateAnimatedLightHook`, `UpdateAnimatedLightsHook`) | `0050de20` (a light form's animation of its light, replaced), the frame's two task sequences `008c7bd0` and `008c7da0` (`0x8C7C4E`, `0x8C7E18`) | With JIP installed, flickering and pulsing lights (placed lamps and fires, magic lights) animate the way JIP does it: a flickering light's brightness and position drift toward random targets up to 6.4 units from where it started, a pulsing light's brightness swings between its full fade and a quarter of it at a steady rate, and lights a mod sets to JIP's "colour shift" drift in colour; then each frame JIP's own lights (above) are put into the scene's lights once, set again from their form when a script asks, animated, and given back when nothing holds them any more (H12) | 3.9 GL-2 |

GL part 2 (H03 to H07, H12 and the `Clone3D` hook) is JIP's own built-in light handling, so it goes in
whenever JIP is installed, with the game-patches row on or off: with JIP installed, flickering and pulsing
lights use JIP's animation and point lights carry JIP's extra fields in every preset, the original-behaviour
one included; this is JIP's own behaviour, not an option (the lead's decision in the review of #700).

Built in GL with its command (#736): H23 (`CastSpellHook`, `0x815EE6`, JIP's own): while `CastImmediate` casts,
`MagicCaster::FindTargets` takes the caster's touch target from its `+0x44` slot (the target as it is) instead
of `+0x18`, so a touch spell a script casts lands at once, without the casting animation's step. Tagged lights in worn or held models (armour, weapons and other biped slot models whose
meshes carry `LIGH_EDID` lights) are listed by group GH2's H10 (`LoadBip01SlotHook` at `0x4ACCF1`, in third
person; `LoadWeaponSlotHook` at `0x4AF0DE`, unless the weapon goes under the player's first-person node).

#### GK: lights in combat

All fix rows (in with the row `NV_JIP_GAME_PATCHES`, off in vanilla); with JIP installed and the row off, each place runs the exe's code unchanged.

| JIP's comment | Exe places | What a player with JIP gets | Built |
|---|---|---|---|
| (none; `AddProjectileLightHook` at `0x9BDC92`, `RemoveProjectileLightHook` at `0x9BC6D9`) | the projectile's start in the world `009bda10` (`0x9BDC92`, its call of the light maker `009c3d90`), `Projectile`'s destructor `009bc470` (`0x9BC6D9`, its call of `009c3e10`) | Shots whose projectile record has a light glow and light what they pass: a point light made from that light record (its colour, radius and fade; flickering and pulsing as JIP animates lights, group GL) rides on the projectile, on its model's `AttachLight` node when it has one, else on its root, and goes when the projectile goes. In the game the projectile's light is made with the projectile reference's radius, which is 0 for a projectile (`TESObjectREFR::GetRadius` `00568cb0` gives a radius only to lights and two marker forms), so it lights nothing (read in the exe, not seen in the game). Which shots glow is the data's: every projectile record that names a light (in the game's files or a mod's), and every record a script gives one with `SetProjectileLight`, which this patch makes visible. A projectile flagged deleted or disabled (form flags `0x20`, `0x800`) gets none. Cost: each lit projectile adds a dynamic scene light while it flies, with no cap, as in JIP, so a crowded energy-weapon fight may cost frame rate; it is measured once before JIP is turned on in any preset (G95) | 3.9 GK |
| (none; `SetMuzzleFlashFadeHook` at `0x9BB906`) | `MuzzleFlash::UpdateLight` `009bb8a0` (`0x9BB906`) | A muzzle flash's light shines at its light record's own fade (brightness) while the flash shows, instead of always 1.0; off, it is 0 as in the game. A record with fade 1.0 looks as before; one at 0.5 half as bright, one at 2.0 twice. nv-rs's guard, with the missing-data guard row (`NV_NVSE_NULL_GUARD`, the fixes preset): a flash whose projectile record or muzzle flash light a script took away gets the game's 1.0; with that row off, as JIP (it reads through null and crashes). As JIP, only the light's brightness is written (the game's setter also counts the light's change number) (G96) | 3.9 GK |
| (none; `SetExplosionLightFadeHook` at `0x9AE68C`) | the explosion's update `009ae5d0` (`0x9AE68C`, its call of `009b1320`) | An explosion's light starts at its light record's own fade (brightness) and fades out over the first half of the explosion's life as in the game (`1 - 2 x age / life`, held between 0 and 1), instead of starting at 1.0 whatever the record says. nv-rs's guard, with the missing-data guard row (`NV_NVSE_NULL_GUARD`): an explosion whose record's light a script took away gets the game's fade; with that row off, as JIP (it reads through null). As JIP, in `float`s and only the brightness written (G97) | 3.9 GK |

#### GX: Havok, pad rumble, mouse

Fixes (with JIP installed and the row `NV_JIP_GAME_PATCHES` on): immobile creatures (turrets and the like,
whose creature record is flagged immobile) no longer drop to the ground when their physics starts: JIP marks
their character controller and the in-air state treats the mark as "not falling" (`0x9313EC`, `0xCD3FDD`); a
fixed physics body follows its object when the object is moved or turned and asks for it, as `SetPos` or
`SetAngle` on a static do (the game only moved such bodies outside a physics world) (`00c65b00`); the pad does
not rumble while the game's controller rumble setting is off (`0xEE820A`); a jump's height counts from the
character's own jump value in physics units (`0xCD4468`). With JIP's `bSneakBoundingBoxFix` (on by default):
the player's and teammates' collision shape is lowered by 6 units while the player sneaks, so a sneaking player
fits under lower ceilings, and goes back when the player stands (`0xC72EA3`, where the controller is given a
shape of JIP's own, and `0x770B0E`, the HUD's sneak test).

Built as part of JIP (in every preset once JIP answers "installed"): `ToggleMouseMovement` turns the mouse's
x and y movement off and on, and the mouse wheel does nothing while its key is disabled (`DisableKey` on the
wheel's up or down code) (`00a239e0`); the player's constructor clears the three bytes after
`bMenuModeButtonClicked` too, the sneak shape's state among them (`0x939258`).

