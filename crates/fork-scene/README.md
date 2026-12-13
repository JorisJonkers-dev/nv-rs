# fork-scene

Scene capture for the nv-rs engine: the place file (a versioned TOML subset), the request the engine reads at start,
and the scene tool (`fork_scene::tool`) that runs, compares, benchmarks and soaks captures through a launcher you give it.
It is pure: no engine and no game data. Its only dependency is `flate2` (PNG encoding).

Part of [nv-rs](https://github.com/JorisJonkers-dev/nv-rs), the Fallout: New Vegas engine of
[raul's trusty toolbox](https://github.com/JorisJonkers-dev/rauls-trusty-toolbox). It is the one nv-rs crate on
crates.io; the engine's other crates are not published (docs/adr/0017-publish-fork-scene-on-crates-io.md). Its version
is its own, not the version of an nv-rs release.

```sh
cargo add fork-scene
```

The place-file format and how to call the library from another program are in `docs/fork/SCENE.md` in the repository.
GPL-3.0-or-later.
