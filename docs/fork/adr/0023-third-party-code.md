# ADR-0023: Third-party code: translate under a licence that allows it, rebuild clean-room otherwise

> A fork decision record kept under `docs/fork/adr/` because `docs/adr/` is upstream-owned. It takes
> the next free number after ADR-0022.

**Status:** Accepted (the owner, 2026-12-14)
**Date:** 2026-12-14
**Issues:** nv-rs#1428 (the epic) and its sub-issues
**Related:** [ADR-0016](../../adr/0016-script-extenders-built-in.md) (the built-in extenders),
[ADR-0018](0018-plugin-dlls-loaded.md) (plugin DLLs loaded), [THIRD-PARTY.md](../THIRD-PARTY.md) (each
third party, its licence and its path)

## Context

Besides the game itself, the fork carries code made from other people's work: script extender plugins
(xNVSE, JIP LN, JohnnyGuitar, kNVSE, AnhNVSE, lStewieAl's Tweaks, MCM's plugin), engine fixes learned
from other plugins (Psycho, two small plugins by lStewieAl), a graphics plugin (Depth Resolve) and
system libraries the game loads (Microsoft's D3DX and DirectSound, RAD's Bink, libvorbis).

That code was made in three ways: translated from published source, translated from a DLL's machine
code or shaders, or written clean-room from public behaviour. Until now there was no rule for which
way is allowed for which third party. Some sources state no licence, and some were read from machine
code when the source was public. Upstream removed its copies of Tweaks and MCM's plugin
(slaterain/nv-rs#1022, #1023) and is rebuilding Tweaks clean-room (slaterain/nv-rs#1085).

The game itself (FalloutNV.exe 1.4.0.525, with the Havok SDK and the MSVC runtime linked into it, read
with fnv_decomp) is not in scope: translating it is the project's method (ADR-0003, ADR-0009).

## Decision

### 1. A licence that allows it: translate, with the notice

When the third party's source is published under a licence compatible with this project's
GPL-3.0-only, the fork may translate it into Rust. Compatible licences include GPL-3.0, GPL-2.0-or-later,
LGPL-2.1 and LGPL-3.0, MIT, BSD, Apache-2.0 and MPL-2.0.

A translation:
- keeps the licence notice and the credits in the crate's `NOTICE` (the full licence text where the
  licence asks for it);
- names, at each translated function, the source file, the function and the commit it comes from
  (`Translated from <name> <version> (<commit>), <file>: <function>`);
- is listed in [THIRD-PARTY.md](../THIRD-PARTY.md) with the licence and the commit.

### 2. Source before binaries

If the third party publishes its source under such a licence, translate from that source, not from
its DLL, its compiled shaders or their disassembly. Code that was read from a binary while a source
was public is translated again from the source.

For a proprietary library the game loads (D3DX, DirectSound, Bink), look first for an open
implementation under a compatible licence (for example Wine's `d3dx9` and `dsound`, or FFmpeg's Bink
decoder, all LGPL-2.1-or-later). Translate from that, and check it against the original's recorded
output. Measurements of the original (inputs and the outputs it gave) are data, not code, and stay
usable as test oracles.

### 3. No licence, no source, or a licence that does not allow it: clean-room

When the source states no licence, is not published, or is under a licence that does not allow
translation into this project, the fork writes its own version clean-room:

- **Two roles.** A spec writer writes what the code must do. A builder writes the code from the spec.
- **Allowed sources for a spec:** all publicly available documentation, including the third party's
  own: its mod page description, readme, documentation tab and changelog, the GECK Wiki and other
  wikis, modding guides and forum write-ups. Also the mods that depend on the third party (their
  compiled scripts, script text, INI, XML, JSON, readmes), observation of the original game with the
  third party installed, and the exe with fnv_decomp. Building from public documentation counts as
  clean-room (the owner, 2026-12-14). Upstream's Tweaks rule (slaterain/nv-rs#1085) is stricter and
  excludes Tweaks' own readme; a rebuild meant for upstream follows that rule as well.
- **Interface facts are not code:** plugin name, version, DLL file name, opcodes, command names,
  parameter lists, return types, co-save ids, INI and setting keys. They may come from the dependent
  mods' compiled scripts and files.
- **Forbidden for both roles:** the third party's source, its binaries or their disassembly, and the
  fork's current translated code and seams for it.
- **Who builds:** a person or a session that has read a forbidden source does not write or build that
  third party's replacement. A builder session gets a checkout without the tainted paths.
- **The spec** lives in `docs/fork/clean-room/<name>.md`, with the source of each line.

### 4. An own functional version is allowed

Where the job is not hard (a small engine fix, a few commands), the fork may skip the two-role process
and write its own version from the game's behaviour and the exe, under the same forbidden-source rule
as section 3. It does not have to match the third party's code. It has to match what is visible.

### 5. Compatible with the old

A rebuild, whether translated again or clean-room, replaces the old code without breaking what
players and mods already have:
- the plugin answers with the same name and a version the dependent mods accept;
- the same opcodes, command names, parameters and return types;
- co-saves written by the original plugin and by the fork's previous crate still load, and the
  rebuild writes records they can read (same co-save id, same record formats);
- the same INI files and keys, the same `Fallout.ini` sections and keys, and the same `NV_*`
  variables for fixes rows;
- tests that show this: compiled scripts and co-saves recorded from the old version, run against the
  new one.

### 6. Old code goes when the replacement is ready

The old crate and its seams stay until the replacement covers what the fork's players use. They are
removed in the replacement's last pull request, together with the divergence records and
`.fork/allowed-divergence.d/` entries that kept them.

### 7. Permission that is not a published licence

A statement that an author gave permission (for example "every mod author gave it", upstream,
2026-11-03, or ADR-0016's "with the authors' permission") is recorded in THIRD-PARTY.md but is not
treated as a licence by this record. Until the owner decides otherwise for a named third party, its
code counts as unlicensed (section 3).

### 8. Documentation in the repository

Relevant parts of that documentation may be included in the repository (in a spec under
`docs/fork/clean-room/`, or beside the code that implements it) when its licence allows it:
- the excerpt names its source (title, address, date saved) and its authors as the licence asks;
- it carries the licence statement, for example "CC BY-SA 2.5, from UESP" or "MIT, ModdingLinked";
- excerpts under a share-alike licence (CC BY-SA) stay in documentation files, not in code;
- excerpts under a non-commercial licence (the GECK Wiki's "limited license to copy anything from
  this site for non-commercial purposes only") are allowed in documentation files under
  `docs/fork/clean-room/` that are marked as such: the file starts with the excerpt's source and the
  line "Excerpts in this file: non-commercial use only, under the source's own terms; not covered by
  the project's GPL-3.0". Such text never goes into code, comments, test data, build inputs
  (`include_str!`, generated files) or release packages. The code stays GPL-3.0-only: the GPL allows
  no further restriction, so a non-commercial term can only cover a separate documentation file;
- text whose licence is not stated, or is "all rights reserved" (most mod pages), is not copied: the
  spec says the same thing in its own words and cites the page.

The licence of each documentation source is listed in THIRD-PARTY.md.

## Consequences

- JIP LN (GPL-3.0), JohnnyGuitar (LGPL-2.1), UI Organizer (MIT), AnhNVSE (GPL-3.0) and libvorbis (BSD)
  stay translations; they need complete notices only.
- Depth Resolve (GPL-3.0, source public) is translated again from its source instead of its DLL and
  shaders.
- lStewieAl's Tweaks, MCM's plugin, kNVSE, the fixes learned from Psycho, VATS Lag Fix and ActorCause
  Save Bloat Fix are rebuilt under section 3 or 4.
- xNVSE (no licence stated) and the proprietary libraries are upstream's crates: their rebuild is
  decided with upstream first, because a rewrite in the fork alone would break every sync.
- A check in `scripts/fork/` (nv-rs#1410) compares each crate's markers with THIRD-PARTY.md: a
  `Translated from <name>` marker for a third party whose path is clean-room fails.
