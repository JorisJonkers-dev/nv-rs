# ADR-0020: The raul-engine contract: the engine is a program with a contract that only grows

> This is a fork decision record kept under docs/fork/adr/ because docs/adr/ is upstream-owned; it uses the next free number of this folder (0019 is the last).

**Status:** Accepted (the Toolbox's owner, 2026-11-30, in the Toolbox's ADR-0026)
**Date:** 2026-11-30

## Context

ADR-0017 links the engine into the launcher (`fork-api`, `fork-play`, `fork-scene`) and starts the game as a child of
the launcher's own binary. That ties an engine release to a launcher release. The engine releases several times a day;
the launcher does not. The Toolbox's ADR-0026 decides that the engine is updated on its own, side by side, and that it
works with any launcher.

## Decision

1. The contract `raul-engine` version 1 is defined in [ENGINE-CONTRACT.md](../ENGINE-CONTRACT.md), with the JSON Schema
   `.fork/schemas/raul-engine-describe.v1.json` for `describe --json`. The calls are `describe`, `check`, `play` and
   `scene`; each is made from what ADR-0017 already links.
2. The contract only grows inside a major: nothing that exists is removed, renamed or given another meaning. A
   non-additive change is a new major that the engine serves next to the old one.
3. A launcher decides from capability ids, never from a version number, and `fork_api::API_VERSION` stays an integer
   for the engine's own use.
4. The fork owns the contract and its schema; the Toolbox keeps a snapshot of each version it supports.
5. This ADR changes no code. The program, the compatibility job and the support meaning of `dev` and `preview` are
   follow-up pull requests, in that order.

## Consequences

- ADR-0017's linked facade stays for launchers that want it; a launcher that uses an engine program uses only the
  contract.
- A schema is published next to the binaries with the other schemas (`cp .fork/schemas/*.json`).
- Removing or retyping anything in version 1 needs a version 2 schema and an ADR.
