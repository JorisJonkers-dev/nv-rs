// SPDX-License-Identifier: GPL-3.0-only
//! The graphics setting `display.vsync` (nv-rs#833): the present mode the player chose. It wins
//! over `NV_PRESENT` (an older key, as `NV_AO` is for `ao.enabled`); none, the default, leaves the
//! choice to `NV_PRESENT` and the game's present interval as before (`crate::window`). Read each
//! time the window's swap chain is configured: at the start, and again when the window is sized,
//! lost or comes back.

use std::sync::atomic::{AtomicU8, Ordering};

/// What the player chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vsync {
    /// Wait for the display's refresh (wgpu `Fifo`): no tearing, the frame rate at most the
    /// refresh.
    On,
    /// Show the newest finished frame at each refresh (wgpu `Mailbox`, `Fifo` where the surface
    /// lacks it): no tearing, the game not held to the refresh.
    Fast,
    /// Show each frame at once (wgpu `Immediate`): may tear, the lowest latency.
    Off,
}

impl Vsync {
    /// The setting's choice id (`game` is none).
    pub fn parse(id: &str) -> Option<Vsync> {
        match id {
            "on" => Some(Vsync::On),
            "fast" => Some(Vsync::Fast),
            "off" => Some(Vsync::Off),
            _ => None,
        }
    }
}

/// 0: none; else 1 + the variant's index.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

/// Sets the choice the swap chain takes from its next configuration on.
pub fn set(v: Option<Vsync>) {
    let n = match v {
        None => 0,
        Some(Vsync::On) => 1,
        Some(Vsync::Fast) => 2,
        Some(Vsync::Off) => 3,
    };
    CHOSEN.store(n, Ordering::Relaxed);
}

/// The choice now.
pub fn get() -> Option<Vsync> {
    match CHOSEN.load(Ordering::Relaxed) {
        1 => Some(Vsync::On),
        2 => Some(Vsync::Fast),
        3 => Some(Vsync::Off),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_set_is_the_choice_read() {
        for v in [Some(Vsync::On), Some(Vsync::Fast), Some(Vsync::Off), None] {
            set(v);
            assert_eq!(get(), v);
        }
    }

    #[test]
    fn the_setting_s_ids_parse() {
        assert_eq!(Vsync::parse("on"), Some(Vsync::On));
        assert_eq!(Vsync::parse("fast"), Some(Vsync::Fast));
        assert_eq!(Vsync::parse("off"), Some(Vsync::Off));
        assert_eq!(Vsync::parse("game"), None);
    }
}
