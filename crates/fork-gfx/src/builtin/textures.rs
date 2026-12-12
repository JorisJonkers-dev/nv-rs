// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `textures` (Textures): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Kind, ModuleSpec, Owns, Setting};

static ANISOTROPY: [Choice; 5] = [
    Choice {
        id: "game",
        label: "The game's",
    },
    Choice {
        id: "x2",
        label: "2x",
    },
    Choice {
        id: "x4",
        label: "4x",
    },
    Choice {
        id: "x8",
        label: "8x",
    },
    Choice {
        id: "x16",
        label: "16x",
    },
];

/// Texture filtering (nv-rs#829): anisotropic filtering forced on the game's samplers
/// (`d3d9_wgpu::state::forced_anisotropy`), as DXVK's `d3d9.samplerAnisotropy` does.
pub static TEXTURES: ModuleSpec = ModuleSpec {
    id: "textures",
    label: "Textures",
    help: "How textures are filtered. The game filters them anisotropically at the level of its own setting (iMaxAnisotropy in FalloutPrefs.ini: 8 when unset and at High, 1 at Low and Medium); at 1, ground and roads blur at grazing angles.",
    settings: &[Setting {
        key: "anisotropy",
        label: "Anisotropic filtering",
        help: "Keeps ground, roads and walls sharp when seen at a shallow angle. The game's: as the game sets each texture. 2x to 16x: at least that level on every mipmapped texture that is filtered, whatever the game's setting; higher is sharper and costs a little more.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &ANISOTROPY, default: "game" },
    }, Setting {
        key: "precise_targets",
        label: "Precise render targets",
        help: "Keeps the game's 8-bit colour render targets in 16 bits per channel (still clamped to 0..1 like the game's): smooth gradients (night sky, fog, dark rooms) show fewer bands. Costs video memory (twice the bytes for those targets) and some bandwidth.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "precise_depth",
        label: "Precise depth",
        help: "Keeps the game's 24-bit depth in 32-bit float on every card, as DXVK's d3d9.useD32forD24 does: far land, roads and LOD seams that flicker against each other (z-fighting) on cards with true 24-bit depth flicker less, and the same on every card. Changes nothing on cards whose 24-bit depth is already 32-bit float (most AMD cards, Apple). Costs some video memory and bandwidth for the depth surfaces.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "dither",
        label: "Smooth last step (dither)",
        help: "Keeps the frame in 16 bits per channel until it is shown, then spreads each colour between two 8-bit steps into a fine fixed grain instead of a hard band: removes the visible bands in the night sky, fog and dark rooms. Colours already on an 8-bit step (menus, the HUD) stay exactly as they were. Costs one small pass per frame and twice the video memory of the back buffer.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }],
    owns: &[
        Owns::GameValue("the texture samplers' filtering (minification and anisotropy)"),
        Owns::GameValue("the format of the game's 8-bit colour render targets (A8R8G8B8, X8R8G8B8)"),
        Owns::GameValue("the format of the game's 24-bit depth surfaces (D24X8, D24S8, INTZ)"),
        Owns::GameValue("the format of the back buffers and how they become the 8-bit frame shown"),
    ],
    cost: "docs/fork/GRAPHICS.md, textures",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[
    ("textures.anisotropy", &["aniso"]),
    ("textures.precise_depth", &["far-behave"]),
];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn depth_stays_as_the_game_makes_it_unless_precise_depth_is_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::FAR_BEHAVE]);
        let specs = specs();
        let presets = presets();
        let precise_depth = |preset: &str, overrides: Option<&str>| {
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
            .module("textures")
            .unwrap()
            .toggle("precise_depth")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!precise_depth(preset, None), "{preset}");
        }
        assert!(precise_depth(
            "original",
            Some("textures.precise_depth=true")
        ));
    }
}
