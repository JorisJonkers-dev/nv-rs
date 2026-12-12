// SPDX-License-Identifier: GPL-3.0-only
//! `post.vignette`: its setting, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, Setting};

pub const SETTING: Setting = Setting {
        key: "vignette",
        label: "Vignette",
        help: "Darkens the picture toward its corners, as a camera lens does: the middle stays, the corners lose up to half their light at 1. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    };

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[];
