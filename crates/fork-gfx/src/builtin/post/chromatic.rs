// SPDX-License-Identifier: GPL-3.0-only
//! `post.chromatic`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "chromatic",
        label: "Lens fringe",
        help: "Colour fringes toward the edges, as a cheap camera lens shows: red spreads outward, blue inward; the middle stays sharp. At 1 a corner shows about 8 pixels of fringe at 2560 wide. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.chromatic", &["lens"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_lens_fringe_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::LENS]);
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
            .slider("chromatic")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 0.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.chromatic=0.4").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.4);
    }
}
