# The release files: capabilities.json and release-manifest.json

A fork-only addition (nothing of it is offered to upstream, and nothing upstream owns was changed for it). A
release build writes two machine-readable files next to the binaries, for the Toolbox (`raul`, in
rauls-trusty-toolbox), which fetches, verifies, installs and starts nv-rs as a subprocess (the Toolbox's ADR-0007).
Until the Toolbox's tool supply lands, nvmod's `install-nv-rs` does the same steps and reads the same files. They
hold names, counts and hashes of this repository's own tables; no game data. Both are engine Contracts: nv-rs
defines and versions them, and the Toolbox snapshots each version a Known-good set names.

| File | Schema | What it says |
| --- | --- | --- |
| `capabilities.json` | `.fork/schemas/nv-rs-capabilities.v1.json` | per built-in script extender (xNVSE, JIP LN and the plugins built in): implemented and total command counts, and the implemented command names |
| `release-manifest.json` | `.fork/schemas/nv-rs-release-manifest.v1.json` | the version, the upstream base commit, the commit and tree the binaries were built from, the expected hashes of the supported `FalloutNV.exe` sections, the play-patch entry, the installation check, and whether a plugins.txt ordering switch exists (`false`) |
| (printed by the engine program, not written by the release build) | `.fork/schemas/raul-engine-describe.v1.json` | what `nv-rs-engine describe --json` prints; see [ENGINE-CONTRACT.md](ENGINE-CONTRACT.md) |

## Where the numbers come from

`scripts/fork/release-files` is a separate workspace (like `scripts/launcher`) that depends on `nvse`, `jip` and
`engine-core` by path, so no upstream file changed.

- **xNVSE**: the commands `nvse::commands::all()` registers plus the `con_*` console re-exports of the name table
  (the README states it: all 654), against the 654 names of `nvse::names::NAMES`.
- **JIP LN**: the real table. The tool builds an engine, installs xNVSE and then JIP as the game would (JIP answering
  "installed"), and counts the commands whose slot has an execute or an eval word, against the commands its slots
  hold (1,117: 1,118 of JIP's 1,150 slots hold a command, and `SetLinkedReference` holds two). This includes the
  commands JIP's identity and hooks register on their own, which are not in `commands::ALL`, so the count is two
  above the README's figure (`GetLNVersion` and `GetNVSEVersionFull`, the identity commands). A command JIP
  registers at two opcodes is one command, counted and named once.
- **The other plugins**: each plugin crate's own command list (JohnnyGuitar, ShowOff, kNVSE, lStewieAl's Tweaks,
  the TTW plugin, AnhNVSE, and MCM's plugin, `mcm::commands::COMMANDS`, nine), against the commands the real plugin
  registers. UI Organizer registers no command, so its entry says 0 of 0; it is listed for its version and its
  condition.
- **Executable**: `engine_core::exe::SECTIONS`, the section table and FNV-1a 64 hashes the engine already checks
  before it maps the player's executable (`.rdata`, `.data`, `.tls`, `CONST` of FalloutNV.exe 1.4.0.525). They
  are hashes of the sections, not of the whole file, so they say the same for the Steam executable and for the same
  executable patched to use more than 2 GB (the patch changes the header, not these sections).
- **Upstream base commit**: the `Upstream-Commit` trailer of the last replayed commit, found as
  `scripts/fork/verify-sync.sh` finds it.

## The play-patch entry

`play-patch` is a crate, not a program: the translations fixed during a play-build run, linked into `nv-viewer`
and registered over the engine's own when the game starts (`host::Host::start`). It takes no base copy and no
instance, and there is no separate step to run; the list is empty on the fork line between play loops. The
manifest therefore says `"standalone_step": false`, `"command": null`. What a manager can run is the installation
check, `nv-viewer <data folder> --check` (exit 0 when `FalloutNV.exe` is the supported build and the run can start),
which the manifest lists as `installation_check`. Any step that takes a base copy and an instance does not exist in
nv-rs today.

## Keeping them true

- `.fork/capabilities.json` is checked in, and written on `fork` by the progress bot after every merge
  (`fork-progress.yml`: `release-files capabilities --out`, validated against its schema, committed with the progress
  pictures). A pull request does not carry it: every command pull request rewrote the same count lines, so two open ones
  conflicted. A pull request that changes it fails ("Generated reports are not carried"; `git checkout origin/fork --
  .fork/capabilities.json`). The `release-files` component runs the tool's tests on every pull request that builds: they
  validate both generated files against the schemas and read the checked-in file as a file of its schema; its content is
  not compared. "Progress counts" and `task catalogue` write the change's own capabilities into the checkout before
  they count (and put fork's file back), so the counts and the catalogue see the commands a pull request adds.
- The release build (`fork-release-build.yml`, job `release-files`) generates both files from the tree it builds,
  validates them against the schemas, and adds them and the schemas to the
  Linux and Windows artefacts. Those artefacts' `SHA256SUMS` list them, and the build attestation covers them.
- The Windows package (`fork-package-windows.yml`, docs/fork/WINDOWS.md) publishes these same files next to its ZIP and installer
  and inside the ZIP; the manifest itself does not change for it.
- Adding an optional field is not a version change; removing, renaming or retyping one is: add `v2` schemas and keep
  writing `v1` for a release.

## Publishing a release (Linux does not wait for Windows)

For a release-please tag (`tag` and `publish` inputs), `publish-linux` and `publish-windows` in `fork-release-build.yml`
run independently after the `guard` job (fork branch, `vX.Y.Z`, release-please commit):

| Job | Waits for | Uploads to the release | Attests |
| --- | --- | --- | --- |
| `publish-linux` | `linux` | `nv-rs-linux-x86_64-dev.tar.gz`, `SHA256SUMS`, `release-manifest.json`, `capabilities.json`, the schemas | those files |
| `publish-windows` | `package` | `nv-rs-preview-<version>-windows-x64.zip`, `nv-rs-setup-<version>-windows-x64.exe`, `SHA256SUMS-windows` | those files |

- The release already exists (release-please made it); neither job creates it. Both use `gh release upload --clobber`, so a
  re-run is idempotent, and share the concurrency group `release-upload-<tag>`, so uploads never overlap.
- `SHA256SUMS` is the Linux file, the one the installing side reads (the Toolbox, and until then nvmod's
  `install-nv-rs`; it looks up only the asset it installs, so a
  release with only the Linux assets verifies). The Windows hashes are in `SHA256SUMS-windows`, which never overwrites it.
- `release-manifest.json` and `capabilities.json` are identical in both builds and carry no per-platform asset list, so
  the Linux-only moment of a release is complete and nothing is "pending". The Windows assets appear when Windows is done.
  The installing side needs no change.
- Date-version builds (no tag) publish nothing; each job uploads its own workflow artefact as soon as it finishes, so the
  Linux artefact (`nv-rs-<version>-linux-x86_64-dev`) can be downloaded while Windows is still running.

## Packages on ghcr.io

After `publish-linux`, `publish-windows` and `publish-macos`, the `packages` job of `fork-release-build.yml` pushes the builds already made as OCI
packages (the Toolbox's ADR-0017, not this repository's record of that number): `ghcr.io/jorisjonkers-dev/nv-rs:<version>-<target>`, `<version>` the tag without `v`, for
`x86_64-unknown-linux-gnu` (the developer build's tree plus `LICENSE`), `x86_64-pc-windows-msvc` (the portable ZIP) and
`universal-apple-darwin` (the universal macOS tarball of the `macos` job plus `LICENSE`, named `nv-rs-<version>-universal-apple-darwin.tar.gz`). Each push
carries source, revision (the tag's commit), licence and description annotations (the description says it is the standalone build, which raul does not use: raul links the engine, see CONSUMING.md) and a build provenance attestation pushed to the registry; the job
then pulls each package anonymously and compares the SHA-256, and adds a package table to the run summary and the release notes.
The macOS build is also a release asset: `nv-rs-macos-universal-dev.tar.gz` (`macos-build`: nv-viewer for
Apple silicon and Intel on two runners in parallel, uncached as every release build; `macos`: joined with `lipo`, laid out by `packaging/macos/package.sh` as `bin/nv-viewer`, `share/nv-rs/` with the
release files and `share/doc/nv-rs/README.txt`) with `SHA256SUMS-macos`, uploaded by `publish-macos`; the Toolbox puts the unpacked
tree under `Resources/components/nv-rs/` of its macOS bundle. The archive carries no launcher program and no `play.sh`: raul is the launcher on macOS (its README says so, nv-rs#387). Republish an existing tag with
`gh workflow run fork-release-build.yml -R JorisJonkers-dev/nv-rs --ref fork -f tag=vX.Y.Z -f publish=true`. A pull request that
touches the workflow runs `fork-packages-dry-run.yml`, which builds one archive and prints what would be pushed, and builds the
macOS archive for real and smoke-tests it. A package is private
after its first push until the owner makes it public once (set the repository variable `NV_RS_FIRST_PACKAGE_PUSH` to `true` to skip
the anonymous check until then).
