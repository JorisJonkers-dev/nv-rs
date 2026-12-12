// SPDX-License-Identifier: GPL-3.0-only
//! `post.tonemap`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Kind, Setting};

static TONEMAP: [Choice; 4] = [
    Choice {
        id: "game",
        label: "None (original)",
    },
    Choice {
        id: "neutral",
        label: "Neutral",
    },
    Choice {
        id: "aces",
        label: "ACES film",
    },
    Choice {
        id: "reinhard",
        label: "Reinhard",
    },
];

pub const SETTING: Setting = Setting {
        key: "tonemap",
        label: "Tone curve",
        help: "How the game's bright light becomes the screen's colours. The original has none: everything above white is cut off, so a bright sky or lamp turns into flat white. Neutral (Khronos PBR Neutral) keeps colours as they are up to three quarters of white and rolls brighter ones off toward white; ACES gives a film look, darker shadows and a soft roll-off; Reinhard compresses every tone and looks flatter and darker. Needs the game's HDR on.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &TONEMAP, default: "game" },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("post.tonemap", &["hdr-tonemap"])];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_tone_curve_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::HDR_TONEMAP]);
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
            .choice("tonemap")
            .to_string()
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), "game", "{id}");
        }
        let set = SettingsFile::parse_overrides("post.tonemap=neutral").unwrap();
        assert_eq!(at("modern", Some(&set)), "neutral");
        // The choices are the curves the seam knows, in its order.
        let ids: Vec<&str> = super::TONEMAP.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["game", "neutral", "aces", "reinhard"]);
    }
}
