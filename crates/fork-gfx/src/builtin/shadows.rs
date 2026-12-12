// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `shadows` (Sun shadows): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Input, Insertion, Kind, ModuleSpec, Owns, Setting};

static SHADOW_QUALITY: [Choice; 3] = [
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
];

/// Cascaded sun shadows (`d3d9_wgpu::sun_shadow`).
pub static SHADOWS: ModuleSpec = ModuleSpec {
    id: "shadows",
    label: "Sun shadows",
    help: "Objects cast shadows from the game's sun and moon light, out to about 140 m. Not in the original game. Vulkan only.",
    settings: &[
        Setting {
            key: "enabled",
            label: "Sun shadows",
            help: "On: the world casts sun and moon shadows. Off: the original's shadows.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: false },
        },
        Setting {
            key: "quality",
            label: "Quality",
            help: "The size of each of the four shadow maps: low 1024, medium 2048, high 4096 pixels. Higher is sharper and costs more memory and time.",
            applies: Applies::NextStart,
            kind: Kind::Choice { options: &SHADOW_QUALITY, default: "medium" },
        },
        Setting {
            key: "characters",
            label: "Characters cast",
            help: "People, creatures and you in third person cast sun shadows too, in place of the game's own character shadows.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: true },
        },
        Setting {
            key: "light_from_sky",
            label: "Light from the sky",
            help: "The shadows point away from the sun disc by day and the moon by night. Off: the original's sun light direction.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: true },
        },
    ],
    owns: &[
        Owns::Switch("NV_SUN_SHADOWS"),
        Owns::Switch("NV_SUN_SHADOWS_CHARACTERS"),
        Owns::Switch("NV_SUN_LIGHT_FROM_SKY"),
        Owns::Pass { name: "sun shadow maps", at: Insertion::AfterWorld, reads: &[Input::Colour, Input::Depth] },
    ],
    cost: "docs/fork/GRAPHICS.md, sun shadows",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("shadows.enabled", &["shadows"])];
