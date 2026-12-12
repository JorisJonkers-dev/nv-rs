// SPDX-License-Identifier: GPL-3.0-only
//! `post.smaa`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Kind, Setting};

static SMAA: [Choice; 5] = [
    Choice {
        id: "off",
        label: "Off",
    },
    Choice {
        id: "low",
        label: "Low",
    },
    Choice {
        id: "medium",
        label: "Medium",
    },
    Choice {
        id: "high",
        label: "High",
    },
    Choice {
        id: "ultra",
        label: "Ultra",
    },
];

pub const SETTING: Setting = Setting {
        key: "smaa",
        label: "SMAA anti-aliasing",
        help: "Smooths the stair steps along edges the game's anti-aliasing leaves (SMAA 1x, without its diagonal search): low and medium find strong edges over short runs, high and ultra fainter ones over longer runs and keep sharp corners. Off is the game's frame.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &SMAA, default: "off" },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.smaa", &["aa"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn smaa_is_the_game_s_frame_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::AA]);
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
            .choice("smaa")
            .to_string()
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), "off", "{id}");
        }
        let set = SettingsFile::parse_overrides("post.smaa=high").unwrap();
        assert_eq!(at("modern", Some(&set)), "high");
    }
}
