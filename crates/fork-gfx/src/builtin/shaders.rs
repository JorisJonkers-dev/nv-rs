// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `shaders` (Shaders): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, ModuleSpec, Owns, Setting};

/// Shaders (nv-rs#524): where the game's shaders come from.
pub static SHADERS: ModuleSpec = ModuleSpec {
    id: "shaders",
    label: "Shaders",
    help: "Where the game's shaders come from. The original takes every shader from its shader package; shader packs (Vanilla Plus shaders, LOD Flicker Fix and others) ship replacements in Data\\Shaders\\Loose that the NVSE plugin Shader Loader puts first.",
    settings: &[Setting {
        key: "loose",
        label: "Loose shaders (Shader Loader)",
        help: "Uses a shader pack's replacement shaders from Data\\Shaders\\Loose before the shader package's, by name, as Shader Loader does. Turn it on when a mod needs Shader Loader; with no loose shaders installed it changes nothing.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "reversed_depth",
        label: "Reversed depth (LOD Flicker Fix)",
        help: "Turns the depth range round, the far plane at 0 and the near plane at 1, as the NVSE plugin LOD Flicker Fix does, so distant land and far objects no longer flicker against each other. Needs the LOD Flicker Fix pack's shaders in Data\\Shaders\\Loose (without all of them it is not used, and the log names the missing ones); it turns loose shaders on too.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "depth_resolve",
        label: "Depth Resolve",
        help: "Makes the changes the NVSE plugin Depth Resolve makes to the game's depth passes, so its shaders can read the scene's depth. Partial: only the water pass's first-person block is changed so far, and the game's shaders do not get the depth yet; the depth copy itself is the graphics layer's. Needs reversed depth on; without it not used.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }],
    owns: &[
        Owns::GameValue("the bytes each named shader of the shader package is made from"),
        Owns::GameValue(
            "the renderer's depth clear value, depth bias, depth function and the projection's depth terms",
        ),
        Owns::GameValue("the water pass's first-person block of the world draw (00870bd0's jump at 00870eb3)"),
    ],
    cost: "docs/fork/GRAPHICS.md, shaders",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[
    ("shaders.loose", &["shader-path"]),
    ("shaders.reversed_depth", &["far-behave"]),
    ("shaders.depth_resolve", &["depth-read"]),
];

/// Capabilities above built only in part: Depth Resolve has one of its seams (the water pass's
/// first-person block); the game's depth texture answered by the copy (its `INTZ` texture) is not
/// built yet.
pub const PARTIAL: &[&str] = &["depth-read"];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn loose_shaders_are_used_only_when_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::SHADER_PATH]);
        let specs = specs();
        let presets = presets();
        let loose = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("shaders")
            .unwrap()
            .toggle("loose")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!loose(preset, None), "{preset}");
        }
        assert!(loose("original", Some("shaders.loose=true")));
    }

    #[test]
    fn reversed_depth_is_used_only_when_chosen() {
        let specs = specs();
        let presets = presets();
        let reversed = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("shaders")
            .unwrap()
            .toggle("reversed_depth")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!reversed(preset, None), "{preset}");
        }
        assert!(reversed("original", Some("shaders.reversed_depth=true")));
    }

    /// Depth Resolve (nv-rs#520): off under every preset and at the original's values; only a choice turns
    /// `shaders.depth_resolve` on.
    #[test]
    fn depth_resolve_is_used_only_when_chosen() {
        let specs = specs();
        let presets = presets();
        let resolve_on = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("shaders")
            .unwrap()
            .toggle("depth_resolve")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!resolve_on(preset, None), "{preset}");
        }
        assert!(resolve_on("original", Some("shaders.depth_resolve=true")));
    }
}
