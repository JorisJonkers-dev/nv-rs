// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `world` (World): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, ModuleSpec, Owns, Setting};

/// The world's look as the game works it out (nv-rs#544): game values, no pass.
pub static WORLD: ModuleSpec = ModuleSpec {
    id: "world",
    label: "World",
    help: "Values of the world the game works out each frame, scaled. The original's at 1.",
    settings: &[Setting {
        key: "fog",
        label: "Fog distance",
        help: "How far off the fog lies, as a multiple of the distances the weather (outdoors) or the cell (indoors) gives: 2 puts the fog twice as far, so far hills and buildings keep their colour; below 1 the fog comes closer. Water fog under water is the game's. 1 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.25, max: 8.0, step: 0.25, default: 1.0 },
    }],
    owns: &[Owns::GameValue(
        "the fog's near and far distances the sky works out each frame (not the water's)",
    )],
    cost: "docs/fork/GRAPHICS.md, world",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("world.fog", &["fog"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_fog_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::FOG]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("world")
            .unwrap()
            .slider("fog")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 1.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("world.fog=2.5").unwrap();
        assert_eq!(at("modern", Some(&set)), 2.5);
    }
}
