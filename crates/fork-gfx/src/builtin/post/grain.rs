// SPDX-License-Identifier: GPL-3.0-only
//! `post.grain`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "grain",
        label: "Film grain",
        help: "A fine grain that changes every frame, strongest in the middle tones; black and white stay clean. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.grain", &["cinematic"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_film_effects_are_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::CINEMATIC]);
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
            [m.slider("vignette"), m.slider("grain")]
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), [0.0, 0.0], "{id}");
        }
        let set = SettingsFile::parse_overrides("post.vignette=0.3,post.grain=0.2").unwrap();
        assert_eq!(at("modern", Some(&set)), [0.3, 0.2]);
    }
}
