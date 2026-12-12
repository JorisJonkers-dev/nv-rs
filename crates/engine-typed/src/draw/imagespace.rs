//! The image-space effect's constant maps (nv-rs#1002): what the draw's second half runs for the water reflection
//! copy (`00b97550`, effect 0x22). The pass being rendered (`011f91e0`) and the current pass (`0126f74c`) are the
//! packet's own words, so they are read through [`super::packet`], not from guest memory.

use super::packet;
use engine_core::ptr::Ptr;
use engine_core::{args, Engine};

/// The geometry's default word (`011f4288`) when its +0x20 is null.
const DEFAULT_WORD: u32 = 0x011f_4288;

// Typed from 00c043f0
/// An image-space shader's constant maps (`thiscall(shader, value)`): the pass being rendered's geometry, its
/// +0x20 (`011f4288` when null) and the +0x34 of its +0xb8; then for the objects at the shader's +0x30 and +0x34,
/// when set and the current pass has a shader at +0x44 and +0x5c respectively, the object's slot 0x78 with that
/// pass shader, the geometry, 0, 0, the +0x34 word, `value`, 0, the geometry's +0x68, the +0x20 word, 0 and 1.
pub fn constant_maps(e: &mut Engine, this: Ptr, value: u32) {
    let base = this.addr();
    let geometry = packet::rendering_geometry(e);
    let mut word = e.mem.u32(geometry.wrapping_add(0x20));
    if word == 0 {
        word = DEFAULT_WORD;
    }
    let inner = e
        .mem
        .u32(e.mem.u32(geometry.wrapping_add(0xb8)).wrapping_add(0x34));
    for (map, shader) in [(0x30u32, 0x44u32), (0x34, 0x5c)] {
        let object = e.mem.u32(base.wrapping_add(map));
        if object == 0 {
            continue;
        }
        let pass = packet::current_pass(e);
        let pass_shader = e.mem.u32(pass.wrapping_add(shader));
        if pass_shader == 0 {
            continue;
        }
        e.vcall(
            object,
            0x78,
            &args![
                pass_shader,
                geometry,
                0u32,
                0u32,
                inner,
                value,
                0u32,
                geometry.wrapping_add(0x68),
                word,
                0u32,
                1u32
            ],
        );
    }
}
