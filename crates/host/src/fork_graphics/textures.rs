// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `textures` (Textures): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `textures` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `textures.anisotropy` (set while the game runs too): the forced level, 0 for the game's.
    pub anisotropy: u32,
    /// `textures.precise_targets` (set at the start only: the game makes its targets then).
    pub precise_targets: bool,
    /// `textures.precise_depth` (set at the start only: the game makes its depth surfaces then).
    pub precise_depth: bool,
    /// `textures.dither` (set at the start only: the game makes its back buffers then).
    pub dither: bool,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("textures").expect("built in");
        let anisotropy = m
            .choice("anisotropy")
            .strip_prefix('x')
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        Levels {
            anisotropy,
            precise_targets: m.toggle("precise_targets"),
            precise_depth: m.toggle("precise_depth"),
            dither: m.toggle("dither"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn the_anisotropy_choice_reaches_the_samplers_level() {
        let level = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.textures.anisotropy
        };
        assert_eq!(level(&[]), 0, "the game's by default");
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=x16")]), 16);
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=x4")]), 4);
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=game")]), 0);
        assert_eq!(level(&[("NV_GFX_PRESET", "original")]), 0);
        assert_eq!(level(&[("NV_GFX_PRESET", "modern")]), 16);
    }

    #[test]
    fn precise_targets_are_off_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.textures.precise_targets
        };
        assert!(!on(&[]), "the game's formats by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(on(&[("NV_GFX", "textures.precise_targets=true")]));
    }

    #[test]
    fn depth_is_made_float_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.textures.precise_depth
        };
        assert!(!on(&[]), "the game's depth formats by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(on(&[("NV_GFX", "textures.precise_depth=true")]));
    }

    #[test]
    fn the_last_step_is_dithered_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.textures.dither
        };
        assert!(!on(&[]), "the game's 8-bit back buffers by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(
            on(&[("NV_GFX_PRESET", "modern")]),
            "modern shows the dithered frame"
        );
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "textures.dither=false")
        ]));
        assert!(on(&[("NV_GFX", "textures.dither=true")]));
    }
}
