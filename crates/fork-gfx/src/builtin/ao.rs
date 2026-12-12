// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `ao` (Ambient occlusion): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Choice, Input, Insertion, Kind, ModuleSpec, Owns, Setting};

static AO_QUALITY: [Choice; 3] = [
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

/// Ambient occlusion: the port's GTAO step (`d3d9_wgpu::scene_light`).
pub static AO: ModuleSpec = ModuleSpec {
    id: "ao",
    label: "Ambient occlusion",
    help: "A soft shade in corners, creases and where things meet the ground. Not in the original game. Vulkan only.",
    settings: &[
        Setting {
            key: "enabled",
            label: "Ambient occlusion",
            help: "On: the shade is drawn. Off: the original's lighting.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: false },
        },
        Setting {
            key: "quality",
            label: "Quality",
            help: "How many directions and steps each pixel searches: low 1 by 4, medium 2 by 4, high 3 by 6. Higher is smoother and costs more.",
            applies: Applies::Live,
            kind: Kind::Choice { options: &AO_QUALITY, default: "medium" },
        },
        Setting {
            key: "strength",
            label: "Strength",
            help: "How dark the shade is, from 0.1 (faint) to 1.0 (all of it).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.1, max: 1.0, step: 0.05, default: 0.7 },
        },
    ],
    owns: &[
        Owns::Switch("NV_AO"),
        Owns::Switch("NV_AO_STRENGTH"),
        Owns::Pass { name: "gtao", at: Insertion::AfterWorld, reads: &[Input::Colour, Input::Depth] },
    ],
    cost: "docs/fork/GRAPHICS.md, ambient occlusion",
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[("ao.enabled", &["ao"])];
