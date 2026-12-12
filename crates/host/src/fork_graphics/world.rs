// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `world` (World): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `world` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `world.fog` (set while the game runs too): the scale of the fog distances.
    pub fog: f32,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("world").expect("built in");
        Levels {
            fog: m.slider("fog") as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn the_fog_is_the_game_s_unless_chosen() {
        let fog = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.world.fog
        };
        assert_eq!(fog(&[]), 1.0, "the game's fog distances by default");
        assert_eq!(fog(&[("NV_GFX_PRESET", "modern")]), 1.0);
        assert_eq!(fog(&[("NV_GFX_PRESET", "performance")]), 1.0);
        assert_eq!(fog(&[("NV_GFX", "world.fog=3")]), 3.0);
    }
}
