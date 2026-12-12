// SPDX-License-Identifier: GPL-3.0-only
//! `post.saturation`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "saturation",
        label: "Saturation",
        help: "How colourful the picture is: 0 is grey, 2 twice the game's colour. Brightness stays. 1 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 2.0, step: 0.05, default: 1.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.saturation", &["color-grade"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_colour_grade_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::COLOR_GRADE]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            );
            let m = r.module("post").unwrap();
            ["exposure", "warmth", "saturation", "contrast"].map(|k| m.slider(k))
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), [0.0, 0.0, 1.0, 1.0], "{id}");
        }
        let set = SettingsFile::parse_overrides(
            "post.exposure=0.5,post.warmth=-0.2,post.saturation=1.2,post.contrast=0.9",
        )
        .unwrap();
        assert_eq!(at("modern", Some(&set)), [0.5, -0.2, 1.2, 0.9]);
    }
}
