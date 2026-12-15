# MCM's plugin: sources

The Mod Configuration Menu's NVSE plugin (`MCM.dll`, "MCM Extensions" version 1, Pelinor; Nexus
newvegas/42507). No public source. Issues: nv-rs#1415 (spec), nv-rs#1416 (build). Rules:
[README.md](README.md).

## Interface (facts)

Opcode base `0x21C0`, nine commands in this order: `GetModINISetting` (`GetModINI`),
`SetModINISetting` (`SetModINI`), `GetMCMFloat`, `SetMCMFloat`, `SetMCMString`, `SetMCMFloatMass`,
`SetMCMStringMass`, `SetMCMModList`, `GetMCMListWidth`. MCM 1.4 added the plugin with the two INI
commands; 1.5 added the other seven.

## Sources

| Source | Address | Saved copy (`docs/sources/`) | Licence | Covers |
|---|---|---|---|---|
| GECK Wiki, "Functions (MCM)" | https://geckwiki.com/index.php?title=Category:Functions_(MCM) | `geckwiki/MCM.md` | non-commercial | the command list |
| GECK Wiki, one page per command | https://geckwiki.com/index.php?title=GetMCMFloat (and the eight others) | `geckwiki/<Command>.md` | non-commercial | syntax, parameters, results |
| MCM on Nexus: description, changelog | https://www.nexusmods.com/newvegas/mods/42507 | `nexusmods-com/MCM.md`, `MCM_LOGS.md` | all rights reserved | versions, what the plugin is for |
| MCM Extender (a separate plugin that extends MCM) | https://www.nexusmods.com/newvegas/mods/93642, https://geckwiki.com/index.php?title=MCM_Extender | `nexusmods-com/MCM_Extender.md`, `_LOGS.md`, `geckwiki/MCM_Extender.md` | all rights reserved; non-commercial | how menus are built on MCM |
| Portmod package page | https://portmod.gitlab.io/fallout-nv/ui/mcm/ | `portmod-docs/fallout-nv_ui_mcm.md` | not stated | package metadata only (small) |
| MCM's own `.esp` scripts and menu XML | the player's installed mod | not saved | the mod's | how MCM itself calls the commands |

## Saved on 2026-12-14

From the archive's `docs/sources/TO-FETCH.md` (nv-linux), rows 1 to 3; all are now saved. Licence of each:
not stated (Nexus), so paraphrase and cite.

- `nexusmods-com/MCM_Guide_v6.txt.md`: the text of "MCM Guide v6", the modder guide from the Files tab:
  the menu XML, tile traits and the `MCM_List` and other options.
- `nexusmods-com/Nexus_forums_Making_your_own_menu_with_MCM.md`: the forum tutorial, first page.
- `nexusmods-com/MCM.md`: the mod page, saved again with its address. The mod has no docs tab.
