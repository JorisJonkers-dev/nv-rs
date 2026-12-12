// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `light` (Light balance): the levels the start sets in the renderer from its values,
//! and their tests.

use engine::sky_sun::AmbientShares;
use fork_gfx::Resolved;

/// The `light` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `light.ambient_exterior` and `light.ambient_interior` (set while the game runs too).
    pub ambient: AmbientShares,
    /// `light.lamp_distance` (set while the game runs too): the scale of the lamps' fade distances.
    pub lamp_distance: f32,
    /// `light.land_lights` (set while the game runs too): extra passes for the lights past a land quad's first three.
    pub land_lights: bool,
    /// `light.far_lights` (set while the game runs too).
    pub far_lights: bool,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("light").expect("built in");
        let ambient = AmbientShares {
            exterior: m.slider("ambient_exterior") as f32,
            interior: m.slider("ambient_interior") as f32,
            night: m.slider("ambient_night") as f32,
            sun: m.slider("sun") as f32,
            moon: m.slider("moon") as f32,
            dome: m.slider("sky_dome") as f32,
            shade: m.slider("shade_fill") as f32,
            moon_height: m.slider("moon_max_height") as f32,
            moon_specular: m.slider("moon_specular") as f32,
        };
        Levels {
            ambient,
            lamp_distance: m.slider("lamp_distance") as f32,
            land_lights: m.toggle("land_lights"),
            far_lights: m.toggle("far_lights"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn the_light_balance_reaches_the_sun_lights_shares() {
        // Nothing chosen: the original's shares, whole.
        let r = resolve_at(&read(env(&[]), None).unwrap(), &Place::default());
        assert_eq!(
            apply(Choice::vanilla(), &r).1.light.ambient,
            AmbientShares::ORIGINAL
        );
        let r = resolve_at(
            &read(
                env(&[(
                    "NV_GFX",
                    "light.ambient_exterior=0.35,light.ambient_interior=0.9",
                )]),
                None,
            )
            .unwrap(),
            &Place::default(),
        );
        assert!(!r.is_original());
        let (c, l) = apply(Choice::vanilla(), &r);
        assert_eq!(c, Choice::vanilla(), "the light balance owns no older key");
        assert_eq!(
            l.light.ambient,
            AmbientShares {
                exterior: 0.35,
                interior: 0.9,
                ..AmbientShares::ORIGINAL
            }
        );
    }

    #[test]
    fn the_lamp_distance_is_the_game_s_unless_chosen() {
        let distance = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.light.lamp_distance
        };
        assert_eq!(distance(&[]), 1.0, "the game's fade by default");
        assert_eq!(distance(&[("NV_GFX_PRESET", "original")]), 1.0);
        assert_eq!(distance(&[("NV_GFX_PRESET", "modern")]), 16.0);
        assert_eq!(distance(&[("NV_GFX", "light.lamp_distance=8")]), 8.0);
    }

    #[test]
    fn land_lights_are_on_in_modern_and_off_otherwise_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.light.land_lights
        };
        assert!(!on(&[]), "the game's three lights by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(!on(&[("NV_GFX_PRESET", "performance")]));
        assert!(on(&[("NV_GFX_PRESET", "modern")]));
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "light.land_lights=false")
        ]));
        assert!(on(&[("NV_GFX", "light.land_lights=true")]));
    }

    #[test]
    fn far_lights_are_on_in_modern_and_off_otherwise_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.light.far_lights
        };
        assert!(!on(&[]), "the game's far view by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(
            on(&[("NV_GFX_PRESET", "modern")]),
            "modern shows the light points by night"
        );
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "light.far_lights=false")
        ]));
        assert!(!on(&[("NV_GFX_PRESET", "performance")]));
        assert!(on(&[("NV_GFX", "light.far_lights=true")]));
    }
}
