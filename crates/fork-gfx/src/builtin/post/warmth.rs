// SPDX-License-Identifier: GPL-3.0-only
//! `post.warmth`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "warmth",
        label: "Warmth",
        help: "Tilts the colours toward orange (above 0) or blue (below 0), up to a tenth more red and a tenth less blue. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: -1.0, max: 1.0, step: 0.05, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[];
