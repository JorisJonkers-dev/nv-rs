# xNVSE: sources

xNVSE (github.com/xNVSE/NVSE; Nexus newvegas/67883). The repository states no licence; upstream's
ADR-0016 records the authors' permission (ADR-0023 section 7). Parked until decided with upstream.
Issue: nv-rs#1421. Rules: [README.md](README.md).

| Source | Address | Saved copy (`docs/sources/`) | Licence | Covers |
|---|---|---|---|---|
| GECK Wiki, "Functions (NVSE)" (558 pages), event handlers (221), scripting pages | https://geckwiki.com/index.php?title=Category:Functions_(NVSE) | `geckwiki/` | non-commercial | commands, events, the script language |
| GECK Wiki, "NVSE Opcode Base" | https://geckwiki.com/index.php?title=NVSE_Opcode_Base | `geckwiki/NVSE_Opcode_Base.md` | non-commercial | the opcode ranges of the plugins |
| xNVSE wiki, "What's New" for 6.1 to 6.4 | https://github.com/xNVSE/NVSE/wiki/xNVSE-6.1,-6.2,-6.3,-6.4:-What%27s-New | `github/xNVSE_NVSE_wiki_...What's-New.md` | none stated | language features by version |
| Nexus: description, changelog | https://www.nexusmods.com/newvegas/mods/67883 | `nexusmods-com/xNVSE.md`, `xNVSE_LOGS.md` | all rights reserved | features by version |

The archive also holds `PluginAPI.h` and the example plugin's `.cpp` and `.h` files. They are code from
a repository with no licence: a clean-room spec writer or builder does not read them.
