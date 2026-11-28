// SPDX-License-Identifier: GPL-3.0-only
//! Which point lights a land quad takes (nv-rs#912, a fork setting: `light.land_lights`). The exe draws a land
//! quad with one lit pass that holds three point lights (`AddLandscapePasses_2x`, `00bdf3e0`) and takes the first
//! three of the quad's lights in its order, so lamps and fires past the third leave the ground they stand on
//! dark however near they are. With the setting on the quad's lit lights are all looked at (up to
//! [`CANDIDATES`]) and the three that reach the quad most are taken; with three or fewer, or the setting off,
//! the list is the exe's, entry for entry.

use std::sync::atomic::{AtomicBool, Ordering};

/// The most lights looked at for one quad.
pub const CANDIDATES: usize = 24;

static ON: AtomicBool = AtomicBool::new(false);

/// Turns the choice on or off from the next frame on.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether the choice is on.
pub fn wanted() -> bool {
    ON.load(Ordering::Relaxed)
}

/// How many lit lights of a quad are looked at: the exe's three with the setting off.
pub fn candidates() -> usize {
    if wanted() {
        CANDIDATES
    } else {
        3
    }
}

/// What reaches a quad from one light: read from its light data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// A point light; another light (the sun, the moon) reaches everywhere.
    pub point: bool,
    pub position: [f32; 3],
    pub colour: [f32; 3],
    /// The light's strength times its scale.
    pub strength: f32,
    /// How far the light goes.
    pub radius: f32,
}

/// The lights' indices that reach the quad (its world bound's centre and radius) most, three at most, in the
/// order they came. A point light's reach is its brightness (the luminance of its colour times its strength)
/// times the linear falloff the shader uses, 1 at the light and 0 at its radius, taken from the nearest point
/// of the quad's bound; a light that is not a point light reaches everywhere at its brightness. Ties keep the
/// exe's order, and with three lights or fewer all of them are kept (the exe's list).
pub fn pick(lights: &[Reach], quad: Option<([f32; 3], f32)>) -> Vec<usize> {
    if lights.len() <= 3 {
        return (0..lights.len()).collect();
    }
    let score = |l: &Reach| -> f32 {
        let brightness =
            (0.299 * l.colour[0] + 0.587 * l.colour[1] + 0.114 * l.colour[2]).max(0.0) * l.strength;
        if !l.point {
            return brightness;
        }
        let fall = match quad {
            Some((centre, size)) if l.radius > 0.0 => {
                let d = ((l.position[0] - centre[0]).powi(2)
                    + (l.position[1] - centre[1]).powi(2)
                    + (l.position[2] - centre[2]).powi(2))
                .sqrt();
                (1.0 - ((d - size).max(0.0) / l.radius)).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        brightness * fall
    };
    let scores: Vec<f32> = lights
        .iter()
        .map(|l| {
            let s = score(l);
            if s.is_nan() {
                0.0
            } else {
                s
            }
        })
        .collect();
    let mut order: Vec<usize> = (0..lights.len()).collect();
    // Best first; equal scores keep their order (a stable sort).
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    order.truncate(3);
    order.sort_unstable();
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f32) -> Reach {
        Reach {
            point: true,
            position: [x, 0.0, 0.0],
            colour: [1.0, 1.0, 1.0],
            strength: 1.0,
            radius: 1000.0,
        }
    }

    #[test]
    fn three_or_fewer_are_all_kept_in_order() {
        let quad = Some(([0.0; 3], 1000.0));
        assert_eq!(pick(&[], quad), Vec::<usize>::new());
        assert_eq!(pick(&[lamp(9e9), lamp(0.0)], quad), vec![0, 1]);
        assert_eq!(pick(&[lamp(9e9), lamp(0.0), lamp(5.0)], quad), vec![0, 1, 2]);
    }

    #[test]
    fn the_nearest_three_of_many_are_taken_in_their_order() {
        let quad = Some(([0.0; 3], 100.0));
        // The first three stand far out of reach; the three after them stand on the quad.
        let lights = [
            lamp(5000.0),
            lamp(4000.0),
            lamp(3000.0),
            lamp(10.0),
            lamp(500.0),
            lamp(0.0),
        ];
        assert_eq!(pick(&lights, quad), vec![3, 4, 5]);
    }

    #[test]
    fn a_brighter_lamp_and_a_sun_light_count_and_ties_keep_the_exe_order() {
        let quad = Some(([0.0; 3], 100.0));
        let mut bright = lamp(300.0);
        bright.strength = 4.0;
        let mut sun = lamp(1e9);
        sun.point = false;
        sun.strength = 2.0;
        let lights = [lamp(100.0), lamp(100.0), lamp(100.0), lamp(100.0), bright, sun];
        // The bright lamp (4 x 0.8) and the sun light (2) beat the equal plain lamps; of those the first wins.
        assert_eq!(pick(&lights, quad), vec![0, 4, 5]);
    }

    #[test]
    fn nan_values_and_a_missing_bound_do_not_panic() {
        let mut odd = lamp(0.0);
        odd.position = [f32::NAN; 3];
        let lights = [odd, lamp(1.0), lamp(2.0), lamp(3.0)];
        assert_eq!(pick(&lights, None).len(), 3);
        assert_eq!(pick(&lights, Some(([0.0; 3], 0.0))).len(), 3);
    }

    #[test]
    fn the_setting_looks_at_three_lights_off_and_many_on() {
        set(false);
        assert_eq!(candidates(), 3);
        set(true);
        assert_eq!(candidates(), CANDIDATES);
        set(false);
    }
}
