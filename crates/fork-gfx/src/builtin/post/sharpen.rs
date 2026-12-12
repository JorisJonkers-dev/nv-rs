// SPDX-License-Identifier: GPL-3.0-only
//! `post.sharpen`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "sharpen",
        label: "Sharpening",
        help: "Contrast-adaptive sharpening (AMD's CAS): soft detail gains, hard edges do not ring. 0 is the game's picture; 0.3 to 0.5 restores what anti-aliasing and the game's blur take; 1 is the most.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.sharpen", &["sharpen"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn sharpening_is_the_game_s_picture_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::SHARPEN]);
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
            .slider("sharpen")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 0.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.sharpen=0.4").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.4);
        let over = SettingsFile::parse_overrides("post.sharpen=3").unwrap();
        assert_eq!(at("original", Some(&over)), 1.0, "clamped to the range");
    }
}
