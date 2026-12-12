// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `ao` (Ambient occlusion): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `ao` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `ao.quality` (set while the game runs too).
    pub quality: d3d9_wgpu::scene_light::Quality,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("ao").expect("built in");
        let ao_quality = d3d9_wgpu::scene_light::Quality::parse(m.choice("quality"))
            .expect("the schema's options");
        Levels {
            quality: ao_quality,
        }
    }
}
