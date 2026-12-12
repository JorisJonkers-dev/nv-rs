// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `display` (Display): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Kind, ModuleSpec, Owns, Setting};

static VSYNC: [Choice; 4] = [
    Choice {
        id: "game",
        label: "The game's",
    },
    Choice {
        id: "on",
        label: "On",
    },
    Choice {
        id: "fast",
        label: "Fast",
    },
    Choice {
        id: "off",
        label: "Off",
    },
];

/// How frames reach the display (nv-rs#833): the present mode (`d3d9_wgpu::vsync`) and the
/// frame limit (the uncapped step's, `host::uncap`).
pub static DISPLAY: ModuleSpec = ModuleSpec {
    id: "display",
    label: "Display",
    help: "How frames reach the screen: vertical sync and a frame limit. The picture is not changed.",
    settings: &[Setting {
        key: "vsync",
        label: "Vertical sync",
        help: "The game's: as the game's present interval and NV_PRESENT choose (on other systems than Windows the newest frame at each refresh). On: wait for each refresh, no tearing. Fast: the newest finished frame at each refresh, no tearing and the game not held back (On where the display lacks it). Off: each frame at once, may tear, the lowest latency.",
        applies: Applies::NextStart,
        kind: Kind::Choice { options: &VSYNC, default: "game" },
    }, Setting {
        key: "frame_limit",
        label: "Frame limit",
        help: "Frames a second at most, 0 for none. Set here, it replaces the run's own limit (iFrameLimit in Fallout.ini's [nv-rs Display], NV_FPS_LIMIT). Needs the fixes preset (the vanilla preset keeps the game's own pacing).",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 360.0, step: 1.0, default: 0.0 },
    }],
    owns: &[
        Owns::Switch("NV_PRESENT"),
        Owns::Switch("NV_FPS_LIMIT"),
    ],
    cost: "docs/fork/GRAPHICS.md, display",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[
    ("display.vsync", &["present-mode"]),
    ("display.frame_limit", &["frame-pacing"]),
];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

    #[test]
    fn the_display_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[
            fork_catalogue::ids::gfx::features::PRESENT_MODE,
            fork_catalogue::ids::gfx::features::FRAME_PACING,
        ]);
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
            let m = r.module("display").unwrap();
            (m.choice("vsync").to_string(), m.slider("frame_limit"))
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), ("game".to_string(), 0.0), "{id}");
        }
        let set =
            SettingsFile::parse_overrides("display.vsync=fast,display.frame_limit=141").unwrap();
        assert_eq!(at("modern", Some(&set)), ("fast".to_string(), 141.0));
    }
}
