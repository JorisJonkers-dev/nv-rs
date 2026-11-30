# The raul-engine contract (version 1)

A fork-only addition. It is the contract between the engine program and a launcher (the Toolbox's `raul`), so the
engine can be updated on its own and still work with any launcher that knows the contract. The decision is the
Toolbox's [ADR-0026](https://github.com/JorisJonkers-dev/rauls-trusty-toolbox/blob/main/docs/adr/0026-the-engine-updates-on-its-own-and-works-with-any-launcher.md)
and this fork's [ADR-0020](adr/0020-the-raul-engine-contract.md). nv-rs owns the contract and versions it (the
Toolbox's ADR-0009); the Toolbox keeps a snapshot of the schema.

Status: **defined, not yet built.** Nothing in this page is a program yet. The calls below say what each one is made
from today, so the build is small, and say how each is checked.

## What it is

The engine is a program, `nv-rs-engine` (the name is confirmed by the pull request that builds it), that a launcher
starts as a process. It is the only way a launcher uses the engine once an engine program is active: the game, the
install check, the benchmark and the pictures all go through it, so one engine version is in play at a time. A
launcher that carries a linked copy of the engine (`fork-api`, `fork-play`, `fork-scene`) keeps it as a fallback only
(Toolbox ADR-0026, decision 2).

| Call | What it does | Made from today |
| --- | --- | --- |
| `nv-rs-engine describe --json` | prints the describe document below | `fork_api::API_VERSION`, `fork_api::CAPABILITIES`, the release manifest's version |
| `nv-rs-engine check --instance <dir> --json` | the install check of the game data | `fork_api::check` (`nv-viewer --check`) |
| `nv-rs-engine play <DATA> [viewer arguments]` | runs the game; the stop file, the environment and the exit codes are PLAY-MODE.md's | `fork_play::play_main` |
| `nv-rs-engine scene <command> ...` | the scene tool: `run`, `sweep`, `soak`, `compare`, `bench`, `bench-compare` | `fork_scene::tool` (`nv-rs-scene`) |

A call that takes long writes `raul-events` lines on stdout (one JSON object per line, the same schema the Toolbox's
`raul-events` uses) and stops at the next safe point when the stop file named in `NV_STOP_FILE` appears. A call the
engine does not know, or arguments it cannot read, end with one plain line on stderr and exit code 2. A cancelled
call is a result (exit code 143 for `play`; the commands of `scene` keep their own), never a crash.

## The describe document

Schema: [`.fork/schemas/raul-engine-describe.v1.json`](../../.fork/schemas/raul-engine-describe.v1.json). Published
next to the binaries with the other schemas.

```json
{
  "schema_version": 1,
  "contract": "raul-engine",
  "contract_majors": [1],
  "engine": {
    "name": "nv-rs",
    "version": "2026-11-30.1",
    "kind": "release",
    "channels": ["stable", "rolling"],
    "released_at": "2026-11-30T09:00:00Z",
    "release_notes": ["Tells when the LOD is out of date"],
    "target": "x86_64-unknown-linux-gnu",
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "api_version": 1
  },
  "game": { "executable_version": "1.4.0.525" },
  "capabilities": ["describe", "check", "play", "play.stop-file", "scene.run", "scene.sweep", "bench.game", "events.raul-events"]
}
```

`engine.version` is the same string as `version` in `release-manifest.json`. `engine.kind` is `release`, `dev` or
`preview` as the release is marked. Only a `release` is supported for players. `engine.channels` says which Toolbox
channels may offer it: `stable` (only once the Toolbox's tests have passed it) and `rolling` for a `release`, `rolling`
alone for `dev` and `preview`. `engine.release_notes` is the "What's new" list, one plain sentence per item, the same as
`release_notes` in `release-manifest.json`; both are optional for a reader. The numbers in the example are made up.

## Capability ids

A capability id is a stable name for something a launcher may offer. These exist in version 1; each is listed only
when the engine really has it.

| Id | Meaning |
| --- | --- |
| `describe` | the describe call (always present) |
| `check` | the install check |
| `play` | run the game |
| `play.stop-file` | a stop file named in `NV_STOP_FILE` ends the game between two frames with status 143 |
| `play.precompile-shaders` | `--precompile-shaders` in the play child |
| `scene.run` | the picture run |
| `scene.sweep` | the stability sweep |
| `scene.soak` | the soak run |
| `scene.compare` | the picture comparison |
| `bench.game` | the in-game benchmark |
| `bench.compare` | the benchmark comparison |
| `events.raul-events` | long calls write `raul-events` lines |

New abilities get new ids.

## The compatibility rules

These bind the engine. The launcher's half is in the Toolbox's ADR-0026.

1. **Additive only inside a major.** A call, a flag, a JSON field, an exit code, an event or a capability id that
   exists is never removed, renamed or given another meaning. A change that cannot be additive is a new contract major
   (`raul-engine/2`), which the engine serves in addition to major 1 (`contract_majors` lists both).
2. **Capabilities, not versions.** A launcher decides what it offers from `capabilities`. `engine.api_version` is the
   engine's own integer and is for information only.
3. **Unknown things are ignored.** The engine ignores unknown fields in a request and unknown flags that begin
   `--x-`; a launcher ignores unknown fields, events and capability ids.
4. **No ceiling.** The engine never refuses a launcher for being older or newer. A launcher declares a floor (a
   contract major and the capability ids it requires); an engine below it is not offered.
5. **A test keeps it honest.** The release build runs the newest engine against every launcher release since the
   Toolbox's floor (the compatibility job is a follow-up ticket); a change that breaks it fails before a release.

## Open questions (answered by the pull request that builds it, before the first engine is on Stable)

- What the v0.27.0 archives hold, and whether each runs the same play entry as the linked engine.
- What `dev` and `preview` mean for support, so the Toolbox knows which builds belong on Stable.
- Whether `nv-rs-engine` is a new binary or a mode of `nv-viewer` (the packaging, PLAY-MODE.md and the DPI manifest
  spike of ADR-0017 decide).
