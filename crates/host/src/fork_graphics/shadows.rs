// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `shadows` (Sun shadows): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `shadows` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `shadows.quality`: the map size.
    pub map_size: u32,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("shadows").expect("built in");
        let shadow_map_size = match m.choice("quality") {
            "low" => d3d9_wgpu::sun_shadow::MAP_SIZES[0],
            "high" => d3d9_wgpu::sun_shadow::MAP_SIZES[2],
            _ => d3d9_wgpu::sun_shadow::MAP_SIZES[1],
        };
        Levels {
            map_size: shadow_map_size,
        }
    }
}
