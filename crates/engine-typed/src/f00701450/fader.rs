// SPDX-License-Identifier: GPL-3.0-only
//! The function at `00701450`: fader `index` has a node, is fading in and is fully opaque.

use engine_core::ptr::Ptr;
use engine_core::Engine;

/// The fader table: three entries of 0x1c bytes (the code multiplies as a signed 32-bit integer,
/// so any index reaches memory).
const FADERS: u32 = 0x011d_8828;
/// The size of a table entry.
const FADER_SIZE: u32 = 0x1c;
/// The double constant 1.0 the alpha is compared with.
const ONE: u32 = 0x0101_2070;

// Typed from 00701450
/// True when the fader has a scene graph node (`+0x10`), its fading-in byte (`+0x08`) is set and its
/// alpha (`+0x14`, a float) equals 1.0 as a double; a NaN alpha is false (`thiscall`, `this` unused).
pub fn is_fully_faded_in(e: &mut Engine, _this: Ptr, index: i32) -> bool {
    let slot = FADERS.wrapping_add((index as u32).wrapping_mul(FADER_SIZE));
    let one = e.mem.f64(ONE);
    e.mem.u32(slot.wrapping_add(0x10)) != 0
        && e.mem.u8(slot.wrapping_add(0x08)) != 0
        && f64::from(e.mem.f32(slot.wrapping_add(0x14))) == one
}
