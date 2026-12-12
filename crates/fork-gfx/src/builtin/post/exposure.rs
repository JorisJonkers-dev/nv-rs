// SPDX-License-Identifier: GPL-3.0-only
//! `post.exposure`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "exposure",
        label: "Exposure",
        help: "Brighter or darker, in stops of light: +1 doubles the light of every pixel, -1 halves it. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: -2.0, max: 2.0, step: 0.1, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[];
