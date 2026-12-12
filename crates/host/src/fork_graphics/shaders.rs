// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `shaders` (Shaders): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `shaders` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `shaders.loose`, or `shaders.reversed_depth`, which turns it on (set at the start only: the game
    /// makes its shaders then).
    pub loose_shaders: bool,
    /// `shaders.reversed_depth` (set at the start only: the renderer takes its depth clear value and bias
    /// as it is made). LOD Flicker Fix needs Shader Loader for its pack's shaders, so it turns
    /// `shaders.loose` on too (owner's decision, 2026-12-12).
    pub reversed_depth: bool,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("shaders").expect("built in");
        Levels {
            loose_shaders: m.toggle("loose") || m.toggle("reversed_depth"),
            reversed_depth: m.toggle("reversed_depth"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn loose_shaders_are_looked_for_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.shaders.loose_shaders
        };
        assert!(!on(&[]), "the shader package's shaders by default");
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(on(&[("NV_GFX", "shaders.loose=true")]));
        assert!(
            on(&[("NV_GFX", "shaders.reversed_depth=true")]),
            "the reversed depth turns them on (LOD Flicker Fix's pack needs Shader Loader)"
        );
    }

    /// nv-rs#533: the depth range is reversed only when chosen; it turns the loose shaders on itself
    /// (LOD Flicker Fix's pack needs Shader Loader).
    #[test]
    fn the_depth_is_reversed_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.shaders.reversed_depth
        };
        assert!(!on(&[]), "the game's range by default");
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(
            on(&[("NV_GFX", "shaders.reversed_depth=true")]),
            "loose shaders need not be chosen as well"
        );
        assert!(on(&[(
            "NV_GFX",
            "shaders.loose=true,shaders.reversed_depth=true"
        )]));
    }
}
