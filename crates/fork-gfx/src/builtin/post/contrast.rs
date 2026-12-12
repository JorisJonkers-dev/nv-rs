// SPDX-License-Identifier: GPL-3.0-only
//! `post.contrast`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
    key: "contrast",
    label: "Contrast",
    help:
        "Spreads the tones away from middle grey (above 1) or toward it (below 1). 1 is the game's.",
    applies: Applies::Live,
    kind: Kind::Slider {
        min: 0.5,
        max: 1.5,
        step: 0.05,
        default: 1.0,
    },
};

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[];
