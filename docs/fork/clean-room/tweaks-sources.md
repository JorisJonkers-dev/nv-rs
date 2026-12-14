# lStewieAl's Tweaks: sources

lStewieAl's Tweaks and Engine Fixes (`nvse_stewie_tweaks.dll`, Nexus newvegas/66347). No public
source with a licence. Issues: nv-rs#1411 (needs list), nv-rs#1412 (script commands and settings),
nv-rs#1413 (engine fixes), nv-rs#1414 (removal of the old crate). Rules: [README.md](README.md).

Upstream's own clean-room rule for Tweaks (slaterain/nv-rs#1085) excludes Tweaks' own readme and
pages. The fork's rule (ADR-0023) allows them. A rebuild meant for upstream uses only the sources
marked "upstream: yes".

## Sources

| Source | Address | Saved copy (`docs/sources/`) | Licence | Covers | Upstream |
|---|---|---|---|---|---|
| Upstream's needs list | https://github.com/slaterain/nv-rs/issues/1085 | | the issue's | what 26 dependent mods ask of Tweaks: `StewieGetValue` (0x2139), `StewVal`, version checks, file names, settings read | yes |
| GECK Wiki, `StewieGetValue` | https://geckwiki.com/index.php?title=StewieGetValue | `geckwiki/StewieGetValue.md` | non-commercial | the command | yes |
| GECK Wiki, "lStewieAl's Tweaks" | https://geckwiki.com/index.php?title=LStewieAl%27s_Tweaks | `geckwiki/LStewieAl's_Tweaks.md` | non-commercial | the plugin's commands and features | check: may restate Tweaks' readme |
| Nexus: description, documentation tab, changelog | https://www.nexusmods.com/newvegas/mods/66347 | `nexusmods-com/lStewieAl_Tweaks.md`, `_DOCS.md`, `_LOGS.md` | all rights reserved | the features, fixes and settings, by version | no (Tweaks' own) |
| VNV INI packs | https://github.com/ModdingLinked/Stewie-Tweaks-INIs | (read on GitHub) | MIT | 253 sections, 1,327 keys with comments | no (the comments are Tweaks' own) |
| A Tweaks INI (gist) | https://gist.github.com/simonLeary42/7806a9f7d5b6e854726c8171e217cbae | `github/simonLeary42_..._nvse_stewie_tweaks.ini.md` | not stated | keys and comments | no |
| Stewie Essentials INI | https://www.nexusmods.com/newvegas/mods/76522 | `nexusmods-com/Stewie_Essentials_INI.md`, `_LOGS.md` | all rights reserved | a third-party choice of settings | yes |
| GECK Wiki, "Engine Bugs (Fallout New Vegas)" | https://geckwiki.com/index.php?title=Engine_Bugs_(Fallout_New_Vegas) | `geckwiki/Engine_Bugs_(Fallout_New_Vegas).md` | non-commercial | the game's own engine bugs and their causes | yes |
| NVAC, NVTF on Nexus | https://www.nexusmods.com/newvegas/mods/53635, https://www.nexusmods.com/newvegas/mods/66537 | `nexusmods-com/NVAC.md`, `NVTF.md` and `_LOGS.md` | all rights reserved | crashes and timing bugs other fixes address | yes |
| Portmod package page | https://portmod.gitlab.io/fallout-nv/base/stewie-tweaks/ | `portmod-docs/fallout-nv_base_stewie-tweaks.md` | not stated | package metadata only (small) | yes |
| Dependent mods' own files | the player's installed mods | | the mods' | the settings and checks they use | yes |

## Still needed (ask the owner)

Listed in the archive's `docs/sources/TO-FETCH.md` (nv-linux), rows 10 to 12.

- Unofficial Patch NVSE (UPNVSE) and YUP (https://www.nexusmods.com/newvegas/mods/51664): descriptions
  and changelogs, for third-party descriptions of the game's bugs (nv-rs#1413).
