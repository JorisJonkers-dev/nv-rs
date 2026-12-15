# Clean-room specs and their sources

The working folder of [ADR-0023](../adr/0023-third-party-code.md): for each third party that the fork
rebuilds clean-room, the documentation sources that may be used (`<name>-sources.md`) and, later, the
spec written from them (`<name>.md`). Epic: nv-rs#1428. Licences of the sources:
[THIRD-PARTY.md](../THIRD-PARTY.md), "Documentation sources".

## The rules, short

- Any public documentation may be used: the third party's own mod page, documentation tab, readme and
  changelog, wikis (the GECK Wiki, UESP), modding guides, forum write-ups. Also the mods that depend on
  it, the original game's behaviour, and the exe with fnv_decomp.
- Never the third party's code or binaries (source, DLL, compiled shaders, disassembly), and never the
  fork's current translated crate for it. A person or session that read them does not write the spec
  or the code.
- The rebuild stays compatible with the old one (ADR-0023 section 5).

## Saved copies

Most documentation sites refuse automated fetches. Saved copies of the pages named in the index files
are kept in the owner's private source archive (`nv-linux`, `docs/sources/`, saved 2026-11-21), under
the path each index gives. They are not copied into this repository. A page that is missing is asked
of the owner, who saves it there.

## Including documentation text

A spec is written in its own words and cites its sources. Text from a source may be included only as
ADR-0023 section 8 allows:

| Source licence | In a spec file | In code, comments, test data, build inputs, release packages |
|---|---|---|
| MIT, BSD, GPL, LGPL | yes, with the notice | yes, with the notice |
| CC BY-SA (UESP) | yes, with attribution and the licence | no |
| Non-commercial (the GECK Wiki) | yes, in a file marked as below | no |
| Not stated, or "all rights reserved" (Nexus pages, the ModdingLinked guides) | no: reword and cite | no |

Interface facts (names, opcodes, syntax, parameter and return types, setting keys) are not text of a
source and may be stated anywhere.

A spec file that includes non-commercial text starts with this notice, the sources listed under it:

```markdown
> Excerpts in this file: non-commercial use only, under the source's own terms; not covered by the
> project's GPL-3.0. Sources: <page title>, <address>, saved <date>; ...
```
