// SPDX-License-Identifier: GPL-3.0-only
//! `post.bloom`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "bloom",
        label: "Bloom strength",
        help: "How strongly bright light glows over its surroundings, as a multiple of the game's bloom: 0 takes the glow away, 2 doubles it. 1 is the game's. Needs the game's HDR on.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 3.0, step: 0.05, default: 1.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.bloom", &["bloom"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_bloom_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::BLOOM]);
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
            .module("post")
            .unwrap()
            .slider("bloom")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 1.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.bloom=0.5").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.5);
    }
}
