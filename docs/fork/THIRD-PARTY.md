# Third-party code in the fork

Each third party whose work the fork's code was made from, apart from the game itself, its licence,
how the code was made, and the path [ADR-0023](adr/0023-third-party-code.md) gives it. Keep this table
current: a pull request that translates from a new third party, or changes how a part is made, updates
its row. Checked on 2026-12-14 against the repositories' licence files, the crates' `NOTICE` files and
the `Translated from` markers on `fork`.

Paths (ADR-0023):
- **translate**: the licence allows translation; keep the notice (section 1).
- **translate from source**: the licence allows it and the source is public, but the code was read
  from a binary; translate again from the source (section 2).
- **clean-room**: no licence, no source, or a licence that does not allow it; rebuild (sections 3 and 4).
- **done**: already clean-room or already a translation with its notice.

| Third party | Fork code | Licence | Source | Made from now | Path | Issue |
|---|---|---|---|---|---|---|
| JIP LN NVSE (jazzisparis) | `crates/jip` | GPL-3.0 | [jazzisparis/JIP-LN-NVSE](https://github.com/jazzisparis/JIP-LN-NVSE) | source, 57.30 (5a30ac4) | done (translate) | #1422 |
| JohnnyGuitar NVSE (carxt) | `crates/johnnyguitar` | LGPL-2.1 | [carxt/JohnnyGuitarNVSE](https://github.com/carxt/JohnnyGuitarNVSE) | source, 5.28 | done (translate) | #1423 |
| UI Organizer (jazzisparis) | `crates/uio` | MIT | [jazzisparis/UIO-User-Interface-Organizer](https://github.com/jazzisparis/UIO-User-Interface-Organizer) | source, 2.30 (426d963) | done (translate) | #1424 |
| AnhNVSE (anhatthezoo) | `crates/anh-nvse` | GPL-3.0 | [anhatthezoo/AnhNVSE](https://github.com/anhatthezoo/AnhNVSE) | source (b9d79b2) | done (translate) | #1420 |
| libvorbis, libogg (Xiph.Org) | `crates/vorbis` | BSD-3-Clause | libvorbis 1.2.0, libogg 1.1.3 | source | done (translate) | |
| Depth Resolve (pr0bability) | `crates/engine-core/src/depth_resolve.rs` and its seams | GPL-3.0 | [pr0bability/fnv-depth-resolve](https://github.com/pr0bability/fnv-depth-resolve) | DLL and shaders, 1.3.0 | translate from source | #1419 |
| xNVSE, with Algohol | `crates/nvse`, parts of `crates/plugin-host` | none stated | [xNVSE/NVSE](https://github.com/xNVSE/NVSE) | source, 6.4.9 (0ccd23a) | clean-room, with upstream (ADR-0016 records the authors' permission; ADR-0023 section 7) | #1421 |
| kNVSE (korri123) | `crates/knvse` | none stated | [korri123/kNVSE](https://github.com/korri123/kNVSE) | source (0777ffb) | clean-room | #1418 |
| lStewieAl's Tweaks | `crates/stewie`, seams in 187 files | none known | archive "Stewie Tweaks Source 10.1" (no public repository) | source, 10.05 | clean-room | #1411 to #1414 |
| MCM's plugin (Pelinor) | `crates/mcm` | none (DLL only) | none | DLL machine code, 1.5 | clean-room | #1415, #1416 |
| VATS Lag Fix (lStewieAl) | the `NV_VATS_LAG` row | none (DLL only) | none found | DLL disassembly | own version (section 4) | #1417 |
| ActorCause Save Bloat Fix (lStewieAl) | the `NV_ACTOR_CAUSE` row | none (DLL only) | none found | DLL disassembly | own version (section 4) | #1417 |
| Psycho (acidpointer) | the `NV_RADIO_LENGTHS` row, part of `NV_THREAD_RACES` | none stated | [acidpointer/psycho](https://github.com/acidpointer/psycho) | source and its notes | own version (section 4) | #1417 |
| D3DX 9 (Microsoft, `d3dx9_38.dll`) | `crates/d3dx-tex`, `engine-platform`'s D3DX | proprietary | none; Wine's `d3dx9` is LGPL-2.1-or-later | DLL machine code | translate from an open implementation, or clean-room; with upstream | #1425 |
| DirectSound (Microsoft, `dsound.dll`, `dsdmo.dll`) | `crates/ds-mix` | proprietary | none; Wine's `dsound` is LGPL-2.1-or-later | DLL machine code | translate from an open implementation, or clean-room; with upstream | #1426 |
| Bink (RAD Game Tools, `binkw32.dll`) | `crates/bink` | proprietary | none; FFmpeg's Bink decoder is LGPL-2.1-or-later | DLL machine code | translate from an open implementation, or clean-room; with upstream | #1427 |
| ShowOff xNVSE (Demorome) | `crates/showoff` | none stated | [Demorome/ShowOff-NVSE](https://github.com/Demorome/ShowOff-NVSE) | public behaviour; four interface facts from the registration list | done (clean-room) | |
| TTW's plugin (`ttw_nvse`) | `crates/ttw-nvse` | none (DLL only) | none | a public command list and TTW's own scripts | done (clean-room) | |
| Cell Offset Generator (WallSoGB) | the `NV_CELL_OFFSETS` row | GPL-3.0 | | the idea only | done | |
| mingw-w64 Direct3D 9 headers | interface declarations | public-domain notice | [mingw-w64](https://github.com/mingw-w64/mingw-w64) | headers | done | |

Not listed: FalloutNV.exe 1.4.0.525 and what is linked into it (the Havok SDK, the MSVC runtime), read
with fnv_decomp. Translating it is the project's method (ADR-0003, ADR-0009).

## Documentation sources

The sources for each clean-room rebuild, with the addresses and saved copies, are indexed in
[clean-room/](clean-room/README.md).

Public documentation is an allowed source for clean-room work (ADR-0023 section 3). Whether its text
may be included in the repository depends on its own licence (section 8). Saved copies of these pages
are kept outside this repository.

| Source | Licence of the text | Include excerpts? |
|---|---|---|
| UESP wiki (en.uesp.net, geck.uesp.net) | CC BY-SA 2.5 (stated on its pages) | yes, in documentation files, with attribution and the licence |
| GECK Wiki (geckwiki.com) | "a limited license to copy anything from this site for non-commercial purposes only" (GECK:General disclaimer, last edited 1 April 2017; read 2026-12-14). Not compatible with GPL-3.0 code | yes, in marked documentation files only (ADR-0023 section 8: non-commercial notice, never in code, test data, build inputs or release packages). A command's syntax, parameter types and return type are interface facts and may be stated anywhere |
| ModdingLinked INI packs (ModdingLinked/Stewie-Tweaks-INIs) | MIT | yes, with the MIT notice |
| Nexus Mods pages (descriptions, docs tabs, changelogs, forums) | the site's "all rights reserved"; a mod's own permissions tab may say more | no, paraphrase and cite |
| Viva New Vegas and The Best of Times guides (ModdingLinked) | not stated on the saved pages | not until the licence is known |
| Projects' own READMEs and docs on GitHub | the repository's licence; none stated for xNVSE, kNVSE, ShowOff and Psycho | only when the repository has a licence that allows it |

