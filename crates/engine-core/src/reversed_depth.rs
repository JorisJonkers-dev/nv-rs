// SPDX-License-Identifier: GPL-3.0-only
//! Reversed depth (nv-rs#533, a fork setting: `shaders.reversed_depth`). The game's projection puts the
//! near plane at depth 0 and the far plane at 1; a 24-bit depth buffer then has most of its steps near the
//! camera, and far land, far objects and the LOD's overlapping shapes fight for the few steps left (the
//! flicker of far terrain). The NVSE plugin LOD Flicker Fix (pr0bability, fnv-lod-flicker-fix, GPL-3.0,
//! read and reimplemented here) turns the range round: the far plane at 0 and the near plane at 1, so the
//! precision is spread over the distance. The engine loads no plugin DLL, so with the setting on it makes
//! the same five changes itself; off, nothing here runs and the depth is the game's.
//!
//! What the plugin changes, each at its place in the exe (FalloutNV.exe 1.4.0.525):
//! - the renderer's depth clear value (+0x5e4, set to 1.0 in its field set-up `00e6b990`, `FLD1` at
//!   `00e6b9b3`): 0.0;
//! - the depth bias the shader manager copies from `010a9478` (-0.00002) into `01200458` in its set-up
//!   from the device (`00b4f710`, the `FLD` at `00b4f932`): +0.00002 ([`DEPTH_BIAS`]);
//! - `NiDX9RenderState::SetRenderState` (`00e88780`; virtual slot 0x68 of the vtables `010ef60c` and
//!   `010f088c`, its only references): `D3DRS_ZFUNC` (23) values turned round ([`zfunc`]);
//! - the renderer's camera set-up (`00e6c780`), perspective (`00e6cbb7`): the projection's `_33` is
//!   `-near / (far - near)` and `_43` `near * far / (far - near)` instead of `far / (far - near)` and
//!   `-near * far / (far - near)`;
//! - the same, orthographic (`00e6caf9`): `_33` is `-1 / (far - near)` and `_43` `far / (far - near)`
//!   instead of `1 / (far - near)` and `-near / (far - near)`.
//!
//! The plugin needs Shader Loader: the pack ships shaders that place the sky and other far shapes at the
//! reversed far plane. The setting is taken only with `shaders.loose` on (the host says so otherwise).

use crate::x87::{x87_load32, x87_m32, x87_mul, x87_store32};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// `D3DRS_ZFUNC`.
pub const ZFUNC: u32 = 23;

/// The depth bias LOD Flicker Fix gives the shader manager (`01200458`) in place of the exe's -0.00002:
/// the same size, toward the camera in the reversed range.
pub const DEPTH_BIAS: f32 = 0.000_02;

/// The depth the renderer clears to with the range reversed (the far plane).
pub const CLEAR: f32 = 0.0;

static ON: AtomicBool = AtomicBool::new(false);
/// How many threads hold a [`ThreadChoice`] (0 in a run: then no thread's own choice is looked at).
static THREAD_CHOICES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static THREAD_ON: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Turns the reversed depth on or off. The renderer reads it as it is set up and at every camera and
/// depth function, so the host sets it once, before the game starts.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether the depth range is reversed: this thread's [`ThreadChoice`] while one is held, else the
/// process's [`set`].
#[inline]
pub fn wanted() -> bool {
    if THREAD_CHOICES.load(Ordering::Relaxed) != 0 {
        if let Some(on) = THREAD_ON.with(Cell::get) {
            return on;
        }
    }
    ON.load(Ordering::Relaxed)
}

/// A choice for the calling thread only, over the process's, until dropped: the seams' tests run side
/// by side in one process and must not see each other's choice.
pub struct ThreadChoice {
    before: Option<bool>,
}

/// Chooses for the calling thread only (see [`ThreadChoice`]).
pub fn for_this_thread(on: bool) -> ThreadChoice {
    THREAD_CHOICES.fetch_add(1, Ordering::Relaxed);
    ThreadChoice {
        before: THREAD_ON.with(|c| c.replace(Some(on))),
    }
}

impl Drop for ThreadChoice {
    fn drop(&mut self) {
        THREAD_ON.with(|c| c.set(self.before));
        THREAD_CHOICES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The depth function with the range reversed (LOD Flicker Fix's table): `LESS` (2) and `GREATER` (5)
/// trade places, as do `LESSEQUAL` (4) and `GREATEREQUAL` (7); `NEVER`, `EQUAL`, `NOTEQUAL` and `ALWAYS`
/// stay; 0, not a `D3DCMPFUNC`, becomes `NEVER` as in the plugin's table. A value past the table (not a
/// `D3DCMPFUNC` either) is passed on unchanged.
pub fn zfunc(value: u32) -> u32 {
    const MAP: [u32; 9] = [1, 1, 5, 3, 7, 2, 6, 4, 8];
    MAP.get(value as usize).copied().unwrap_or(value)
}

/// The value `NiDX9RenderState::SetRenderState` sends for `state` while the range is reversed: the depth
/// function turned round, every other state as given.
#[inline]
pub fn render_state(state: u32, value: u32) -> u32 {
    if state == ZFUNC && wanted() {
        zfunc(value)
    } else {
        value
    }
}

/// The projection's `_33` and `_43` (as `f32` bits) with the range reversed, from the stored
/// `1 / (far - near)` (`inverse_range`) and the frustum's near and far planes (bits), with the x87's
/// steps of the plugin's patched code: perspective `FMUL near; FCHS; FSTP _33; FLD near; FMUL far;
/// FMULP; FSTP _43`, orthographic `FCHS; FST _33; FCHS; FMUL far; FSTP _43`.
pub fn projection(ortho: bool, inverse_range: u32, near: u32, far: u32) -> (u32, u32) {
    let inv = x87_load32(inverse_range);
    if ortho {
        (x87_store32(-inv), x87_store32(x87_mul(inv, x87_m32(far))))
    } else {
        let m33 = x87_store32(-x87_mul(inv, x87_m32(near)));
        let near_far = x87_mul(x87_load32(near), x87_m32(far));
        (m33, x87_store32(x87_mul(inv, near_far)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_functions_turn_round_and_the_rest_stay() {
        // D3DCMP_NEVER 1, LESS 2, EQUAL 3, LESSEQUAL 4, GREATER 5, NOTEQUAL 6, GREATEREQUAL 7, ALWAYS 8.
        let turned: Vec<u32> = (0..=8).map(zfunc).collect();
        assert_eq!(turned, [1, 1, 5, 3, 7, 2, 6, 4, 8]);
        for f in 1..=8 {
            assert_eq!(zfunc(zfunc(f)), f, "turning twice gives the game's {f}");
        }
        assert_eq!(zfunc(9), 9);
        assert_eq!(zfunc(0x7fff_ffff), 0x7fff_ffff);
    }

    /// The reversed projection puts the near plane at depth 1 and the far plane at 0, perspective and
    /// orthographic.
    #[test]
    fn the_projection_puts_the_far_plane_at_zero() {
        let (near, far) = (10.0f32, 350_000.0f32);
        let inverse = (1.0 / (far - near)).to_bits();
        let (m33, m43) = projection(false, inverse, near.to_bits(), far.to_bits());
        let (m33, m43) = (f32::from_bits(m33), f32::from_bits(m43));
        let depth = |z: f32| (m33 * z + m43) / z;
        assert!((depth(near) - 1.0).abs() < 1e-4, "{}", depth(near));
        assert!(depth(far).abs() < 1e-6, "{}", depth(far));
        assert!(depth(1000.0) > depth(2000.0), "nearer is deeper");
        let (m33, m43) = projection(true, inverse, near.to_bits(), far.to_bits());
        let (m33, m43) = (f32::from_bits(m33), f32::from_bits(m43));
        let depth = |z: f32| m33 * z + m43;
        assert!((depth(near) - 1.0).abs() < 1e-4, "{}", depth(near));
        assert!(depth(far).abs() < 1e-4, "{}", depth(far));
    }

    #[test]
    fn a_thread_s_choice_is_its_own() {
        assert!(!wanted());
        {
            let _on = for_this_thread(true);
            assert!(wanted());
            assert_eq!(render_state(ZFUNC, 4), 7);
            assert_eq!(render_state(ZFUNC + 1, 4), 4, "other states stay");
            let other = std::thread::spawn(wanted).join().unwrap();
            assert!(!other, "another thread keeps the process's choice");
        }
        assert!(!wanted());
        assert_eq!(render_state(ZFUNC, 4), 4);
    }

    #[test]
    fn the_bias_is_the_exe_s_turned_round() {
        // `010a9478` holds -0.00002 (bits b7a7c5ac).
        assert_eq!(f32::from_bits(0xb7a7_c5ac), -DEPTH_BIAS);
    }
}
