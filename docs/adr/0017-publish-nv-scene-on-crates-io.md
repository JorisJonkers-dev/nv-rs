# ADR-0017: Only nv-scene is published on crates.io

**Status:** Proposed (lead, 2026-12-13; the owner chose the scope)
**Date:** 2026-12-13

## Context

The Toolbox consumes three nv-rs crates through a git submodule and paths: `nv-scene`, `fork-api` and `fork-play`.
Publishing the ones it uses would let it depend on versions (rauls-trusty-toolbox#1101). Nothing is published by the
change that records this: there is no crates.io token yet, and the first publish is the owner's call.

The dependency closure of the three is 63 of the workspace's 70 crates: `fork-api` with its `engine` feature pulls in
`host` and through it the whole engine (54 crates), `fork-play` adds the play-mode entry point (61). Of the 63 names, 14 are
taken on crates.io (`bink`, `engine`, `engine-core`, `esm`, `fomod`, `fos`, `host`, `jip`, `mcm`, `mp3`, `plugin-host`,
`qos`, `uio`, `vorbis`), several of them generic words that cannot be claimed. The engine also builds against a patched,
vendored `wgpu-hal` (`[patch.crates-io]`, `vendor/wgpu-hal`); a patch is not part of a package, so a published engine
would build against the stock crate and not be the engine that is tested.

## Decision

Publish `nv-scene` only. Its closure is itself (one external dependency, `flate2`), its name is free, and it holds no
engine code. `fork-api` and `fork-play` stay consumed from the submodule; no crate is renamed.

The fork's own crates other than `nv-scene` are `publish = false`. Upstream's crate manifests are not changed: they
are outside the overlay, so `verify-sync` would count a `publish = false` line in each as divergence, and every sync
would have to replay it. They stay publishable by Cargo's rules, which is harmless because nothing runs
`cargo publish --workspace`: the release and `task publish:dry-run` publish the packages named in `PACKAGES` one by one,
and `task publish:consistency` fails when a package of `PACKAGES` is `publish = false`, or a crate of the fork's own
(`.fork/overlay-paths`) is neither listed nor `publish = false`.

If `fork-api` is published later without its `engine` feature (its four readers and `fork-tables`), `check` would first
have to move out of `host`, and `esm` and `fos` would need other names.

## Version

`nv-scene` has its own version in `crates/nv-scene/Cargo.toml`, not the version of an nv-rs release: release-please
(`release-type: simple`) never touches a `Cargo.toml`, so that `distribution/DEPENDENCY-LOCK.sha256` stays valid, and the
crates of the workspace are all 0.1.0. A pull request that changes what `nv-scene` publishes raises its version by hand
(and `Cargo.lock`); the `crates-io` job of `release.yml` runs at every release, publishes the version if crates.io does
not have it and otherwise does nothing. The Toolbox depends on `nv-scene = "0.1"`, a version of the crate.

## What a package holds

`src/` (the library and the `nv-scene` program), `scenes/` (the five built-in suites of `tool::SUITES`), `Cargo.toml`,
a short `README.md` and a copy of `LICENSE`: 26 files, 464 KiB, 127 KiB compressed. `scenes/` holds copies of five files of
`docs/fork/scenes`, because `include_str!` cannot reach outside a package; `task publish:consistency` fails when a copy
differs from its original or the licence copy differs from the root `LICENSE`. Tests of the crate that read other
scene files of `docs/fork/scenes` stay in the repository. The package holds no game data: place names and coordinates
only.

## Release

`release.yml` has a `crates-io` job after `release-please`, independent of the platform builds and the ghcr.io packages
(`fork-release-build.yml`, unchanged), which a failed runner cannot hold back. It publishes `PACKAGES`, skips a version that
is already on crates.io, and authenticates by Trusted Publishing, with the secret `CARGO_REGISTRY_TOKEN` as fallback for
the first version. A dispatch with `tag` runs it alone. `task publish:dry-run` (the lint job of `fork-ci.yml` and
`task check`) runs `cargo publish --package nv-scene --dry-run --locked` on every pull request.

## Licence

`nv-scene` is `GPL-3.0-only`: its manifest says so itself, as every one of its source files does
(`SPDX-License-Identifier: GPL-3.0-only`). It does not inherit the workspace's `GPL-3.0-or-later`, which is upstream's
licence for the engine. Version 0.1.0 was published with `GPL-3.0-or-later` in its metadata by mistake; 0.1.1 corrects
it.
