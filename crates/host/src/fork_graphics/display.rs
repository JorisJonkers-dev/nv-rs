// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `display` (Display): the levels the start sets in the renderer from its values,
//! and their tests.

use fork_gfx::Resolved;

/// The `display` module's levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `display.vsync`: the present mode chosen, `None` for the game's (read when the swap chain is
    /// configured).
    pub vsync: Option<d3d9_wgpu::vsync::Vsync>,
}

impl Levels {
    /// The levels from the resolved settings.
    pub fn from_settings(r: &Resolved) -> Levels {
        let m = r.module("display").expect("built in");
        Levels {
            vsync: d3d9_wgpu::vsync::Vsync::parse(m.choice("vsync")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::env;
    use super::super::*;

    #[test]
    fn the_display_settings_replace_the_older_keys_only_when_set() {
        use d3d9_wgpu::vsync::Vsync;
        let at = |pairs: &[(&str, &str)], before: Choice| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            let (c, l) = apply(before, &r);
            (c.frame_limit, l.display.vsync)
        };
        // Nothing set: the run's own limit (launcher, Fallout.ini, NV_FPS_LIMIT) and the game's mode.
        let mut limited = Choice::vanilla();
        limited.frame_limit = 60;
        assert_eq!(at(&[], limited.clone()), (60, None));
        assert_eq!(
            at(&[("NV_GFX_PRESET", "modern")], limited.clone()),
            (60, None)
        );
        // Set: it wins, 0 included (no limit).
        assert_eq!(
            at(&[("NV_GFX", "display.frame_limit=141")], limited.clone()),
            (141, None)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.frame_limit=0")], limited.clone()),
            (0, None)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=off")], limited.clone()),
            (60, Some(Vsync::Off))
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=on")], limited.clone()).1,
            Some(Vsync::On)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=fast")], limited).1,
            Some(Vsync::Fast)
        );
    }
}
