// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `post` (Picture): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `post` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// The `post` module's picture steps at the present (set while the game runs too).
    pub present_fx: d3d9_wgpu::present_fx::Params,
    /// `post.smaa` (set while the game runs too).
    pub smaa: d3d9_wgpu::smaa::Quality,
    /// `post.tonemap` and `post.bloom` (set while the game runs too): the HDR seam's values.
    pub hdr: d3d9_wgpu::hdr_combine::Params,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("post").expect("built in");
        Levels {
            present_fx: present_fx(m),
            smaa: d3d9_wgpu::smaa::Quality::parse(m.choice("smaa")).expect("the schema's options"),
            hdr: hdr(m),
        }
    }
}

/// The `post` module's values as the picture steps take them.
fn present_fx(m: &fork_gfx::ModuleSettings) -> d3d9_wgpu::present_fx::Params {
    d3d9_wgpu::present_fx::Params {
        sharpen: m.slider("sharpen") as f32,
        exposure: m.slider("exposure") as f32,
        warmth: m.slider("warmth") as f32,
        saturation: m.slider("saturation") as f32,
        contrast: m.slider("contrast") as f32,
        vignette: m.slider("vignette") as f32,
        grain: m.slider("grain") as f32,
        chromatic: m.slider("chromatic") as f32,
    }
}

/// The `post` module's values as the HDR seam takes them (`d3d9_wgpu::hdr_combine`).
fn hdr(m: &fork_gfx::ModuleSettings) -> d3d9_wgpu::hdr_combine::Params {
    d3d9_wgpu::hdr_combine::Params {
        curve: d3d9_wgpu::hdr_combine::Curve::parse(m.choice("tonemap")),
        bloom: m.slider("bloom") as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn smaa_is_drawn_only_when_chosen() {
        use d3d9_wgpu::smaa::Quality;
        let smaa = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.smaa
        };
        assert_eq!(smaa(&[]), Quality::Off, "the game's frame by default");
        assert_eq!(smaa(&[("NV_GFX_PRESET", "modern")]), Quality::Off);
        assert_eq!(smaa(&[("NV_GFX", "post.smaa=ultra")]), Quality::Ultra);
        assert_eq!(smaa(&[("NV_GFX", "post.smaa=low")]), Quality::Low);
    }

    #[test]
    fn the_tone_curve_is_the_game_s_unless_chosen() {
        use d3d9_wgpu::hdr_combine::Curve;
        let curve = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.hdr.curve
        };
        assert_eq!(curve(&[]), Curve::Original, "the game's pass by default");
        assert_eq!(curve(&[("NV_GFX_PRESET", "modern")]), Curve::Original);
        assert_eq!(curve(&[("NV_GFX_PRESET", "performance")]), Curve::Original);
        assert_eq!(
            curve(&[("NV_GFX", "post.tonemap=neutral")]),
            Curve::PbrNeutral
        );
        assert_eq!(curve(&[("NV_GFX", "post.tonemap=aces")]), Curve::Aces);
        assert_eq!(
            curve(&[("NV_GFX", "post.tonemap=reinhard")]),
            Curve::Reinhard
        );
    }

    #[test]
    fn the_bloom_is_the_game_s_unless_chosen() {
        let bloom = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.hdr
        };
        assert!(bloom(&[]).is_original(), "the game's pass by default");
        assert!(bloom(&[("NV_GFX_PRESET", "modern")]).is_original());
        assert_eq!(bloom(&[("NV_GFX", "post.bloom=0")]).bloom, 0.0);
        let both = bloom(&[("NV_GFX", "post.bloom=2,post.tonemap=aces")]);
        assert_eq!(both.bloom, 2.0);
        assert_eq!(both.curve, d3d9_wgpu::hdr_combine::Curve::Aces);
    }

    #[test]
    fn sharpening_reaches_the_picture_steps_only_when_chosen() {
        let sharpen = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.present_fx
        };
        assert!(sharpen(&[]).is_original(), "the game's frame by default");
        assert!(sharpen(&[("NV_GFX_PRESET", "modern")]).is_original());
        assert_eq!(
            sharpen(&[("NV_GFX", "post.sharpen=0.35")]).sharpen,
            0.35,
            "post.sharpen"
        );
    }

    #[test]
    fn the_colour_grade_reaches_the_picture_steps_only_when_chosen() {
        let fx = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.present_fx
        };
        assert!(!fx(&[]).grades(), "the game's colours by default");
        assert!(!fx(&[("NV_GFX_PRESET", "modern")]).grades());
        let p = fx(&[(
            "NV_GFX",
            "post.exposure=0.5,post.warmth=-0.25,post.saturation=1.25,post.contrast=0.75",
        )]);
        assert_eq!(
            (p.exposure, p.warmth, p.saturation, p.contrast),
            (0.5, -0.25, 1.25, 0.75)
        );
    }

    #[test]
    fn the_film_effects_reach_the_picture_steps_only_when_chosen() {
        let fx = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.post.present_fx
        };
        assert!(!fx(&[]).films(), "the game's picture by default");
        assert!(!fx(&[("NV_GFX_PRESET", "modern")]).films());
        let p = fx(&[("NV_GFX", "post.vignette=0.25,post.grain=0.5")]);
        assert_eq!((p.vignette, p.grain), (0.25, 0.5));
        assert!(!fx(&[]).films() && p.chromatic == 0.0);
        let p = fx(&[("NV_GFX", "post.chromatic=0.6")]);
        assert!(p.films());
        assert_eq!(p.chromatic, 0.6);
    }
}
