# mbx: the compile cache, locally and in CI

[mbx](https://mr-boxington.jdx.dev) (mr-boxington, `jdx/mr-boxington`) runs every `rustc` of a Cargo build through a
content-addressed store: a crate whose inputs did not change is taken from the store instead of compiled, also when
the crate is one of the workspace's and also in another checkout. The version is pinned in `mise.toml`; the
workspace settings are in [`.mbx.toml`](../../.mbx.toml).

## Local use

1. `mise install` (installs `mbx` with the other tools of `mise.toml`), then `mbx setup` once. It installs a Cargo shim
   and prints its folder (on macOS `~/Library/Application Support/mbx/bin`); put that folder first on `PATH`.
   `mbx setup --status` and `mbx doctor` check it; `command -v cargo` names the shim.
2. For a shell that is not set up (an agent session, a script), keep the lines in an env file and source it first, for
   example `~/.config/mbx-agents.env`:

   ```sh
   export PATH="$HOME/Library/Application Support/mbx/bin:$PATH"   # the shim folder `mbx setup` printed
   export MBX_CACHE_DIR="$HOME/.cache/mbx"                         # one store for every checkout
   export MBX_GC_MAX_TOTAL_SIZE=80GiB                              # store, managed targets and incremental state
   ```

   and run `. ~/.config/mbx-agents.env; cargo test -p <crate>`.
3. `target/` becomes a link to a target folder mbx manages under its cache folder. Do not set `CARGO_TARGET_DIR`,
   `--target-dir` or `build.target-dir`: they turn the managed target off. Do not delete the cache by hand; `mbx gc`
   keeps it within its sizes.

`share_workspace_root = true` (in `.mbx.toml`) gives rustc a placeholder instead of the checkout's path, so a crate
built in one worktree is a hit in every other worktree. The cost: panic locations, `file!()` and debug info show the
placeholder. `env!("CARGO_MANIFEST_DIR")` is still the real folder, so tests that read files beside them still work.

What a build did:

- `mbx explain --last`: the newest build of this checkout, every miss (a unit that was compiled) with its cause against
  an earlier recording of the same unit (a changed source file, a changed flag or feature, a changed dependency).
  "no cache misses were recorded" means everything came from the store.
- `mbx explain test -p <crate>`: runs the build and explains it.
- `mbx stats` (savings), `mbx cache stats` (store size), `mbx tui` (live, across every build on the machine).

## In CI

The component jobs named by `MBX` in [`fork-build.yml`](../../.github/workflows/fork-build.yml) use mbx instead of
`Swatinem/rust-cache`. The action `jdx/mr-boxington-action` is not on the repository's list of allowed actions, so
the jobs do what its "objects" mode does with allowed actions:

- `jdx/mise-action` installs the pinned `mbx`; `mbx setup` puts the shim on `PATH`.
- `actions/cache/restore` restores the newest bundle of the job's cache group (key `mbx-v1-<cache>-<os>-<hash of
  Cargo.lock and rust-toolchain.toml>-<commit>`, restored by prefix) with the crates.io sources, and `mbx cache import`
  moves it into the store and restores Cargo's state into the empty target folder.
- Every build of the job runs with `MBX_CACHE_EXPORT_GROUP`; after a successful job on a push to `fork`,
  `mbx cache export --group ... --format directory` writes what those builds used or produced and `actions/cache/save`
  saves it. Pull requests only restore.

Measurements and the comparison with `rust-cache`: [`CI-SPEED.md`](CI-SPEED.md).
