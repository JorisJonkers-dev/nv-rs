// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `water` (Water): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `water` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `water.placed_reflections` (set while the game runs too).
    pub placed_reflections: engine::placed_reflections::Level,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("water").expect("built in");
        Levels {
            placed_reflections: placed_reflections(m.choice("placed_reflections")),
        }
    }
}

/// `water.placed_reflections`' choice as the engine's level.
fn placed_reflections(choice: &str) -> engine::placed_reflections::Level {
    use engine::placed_reflections::Level;
    match choice {
        "low" => Level::Low,
        "high" => Level::High,
        _ => Level::Game,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn placed_water_reflects_the_sky_only_unless_chosen() {
        use engine::placed_reflections::Level;
        let level = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.water.placed_reflections
        };
        assert_eq!(
            level(&[]),
            Level::Game,
            "the game's sky reflection by default"
        );
        assert_eq!(level(&[("NV_GFX_PRESET", "original")]), Level::Game);
        assert_eq!(level(&[("NV_GFX_PRESET", "modern")]), Level::High);
        assert_eq!(
            level(&[("NV_GFX", "water.placed_reflections=low")]),
            Level::Low
        );
    }
}
