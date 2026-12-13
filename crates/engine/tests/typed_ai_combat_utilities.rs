//! Differential tests for `engine_typed::ai::combat_utilities` (55 functions, `009a64d0`..`009a9f20`)
//! against `engine_fallout_ai::units::fallout_ai::combatutilities`.

use engine as _;
use engine_core::prelude::*;
use engine_core::x87::{
    x87_fadd, x87_fcom, x87_fdiv, x87_quiet_bits, X87Ext, X87_STATUS_C0, X87_STATUS_C3,
};

#[path = "typed_ai_combat_utilities/facing.rs"]
mod facing;
#[path = "typed_ai_combat_utilities/los.rs"]
mod los;
#[path = "typed_ai_combat_utilities/projection.rs"]
mod projection;
#[path = "typed_ai_combat_utilities/sectors.rs"]
mod sectors;

/// Fork: the members of `ai` and `cell_refs` these cases stand in (slaterain/nv-rs#1498 and #1501 type them, stacked
/// here before this suite's pull request). A stand-in over a member would run on one side only, so
/// the cases name [`AI`] without them and reach them by address, as the translation does.
const STOOD_IN_MEMBERS: &[u32] = &[
    0x0088_54d0,
    0x008b_e1b0,
    0x008b_e420,
    0x0093_6da0,
    0x0096_3730,
    0x0096_5620,
    0x0096_6980,
    0x0096_69c0,
    0x009c_0d80,
    // In `cell_refs` since slaterain/nv-rs#1501.
    0x0045_7910,
];

/// Fork: [`engine_typed::ai::AI`] without [`STOOD_IN_MEMBERS`].
static AI: engine_core::typed::Family = engine_core::typed::Family {
    name: "ai",
    id: engine_typed::ai::FAMILY,
    past_gate: engine_typed::ai::AI.past_gate,
    threads: engine_typed::ai::AI.threads,
    stage2: engine_typed::ai::AI.stage2,
    funcs: || {
        (engine_typed::ai::AI.funcs)()
            .into_iter()
            .filter(|(addr, _)| !STOOD_IN_MEMBERS.contains(addr))
            .collect()
    },
};

/// Fork: [`engine_typed::cell_refs::CELL_REFS`] without [`STOOD_IN_MEMBERS`].
static CELL_REFS: engine_core::typed::Family = engine_core::typed::Family {
    name: "cell_refs",
    id: engine_typed::cell_refs::FAMILY,
    past_gate: engine_typed::cell_refs::CELL_REFS.past_gate,
    threads: engine_typed::cell_refs::CELL_REFS.threads,
    stage2: engine_typed::cell_refs::CELL_REFS.stage2,
    funcs: || {
        (engine_typed::cell_refs::CELL_REFS.funcs)()
            .into_iter()
            .filter(|(addr, _)| !STOOD_IN_MEMBERS.contains(addr))
            .collect()
    },
};

/// Faithful `GetUnclampedZAngleFromVector` (`004b1550`) stand-in shared by `facing`, `los`, and
/// `projection`: follows `004b1550..004b15db` and `004b1460..004b147e` (`x / y`, `atan`, `+ pi`
/// when `y < 0`, `pi/2` / `3*pi/2` when `y == 0`), rounding each dword store under the guest x87
/// control word via `X87Ext::store32`.
pub(crate) fn unclamped_z_angle_from_vector_stand_in(e: &mut Engine, a: &[u32]) -> Ret {
    const DOUBLE_PI_BITS: u64 = 0x4009_21fb_6000_0000;
    const HALF_PI_BITS: u32 = 0x3fc9_0fdb;
    const THREE_HALVES_PI_BITS: u32 = 0x4096_cbe4;

    let x_bits = e.mem.u32(a[0]);
    let y_bits = e.mem.u32(a[0].wrapping_add(4));
    let x_ext = X87Ext::load32(x_bits);
    let y_ext = X87Ext::load32(y_bits);
    let zero = X87Ext::load64(0.0);

    let angle_bits = if x87_fcom(y_ext, zero) == X87_STATUS_C3 {
        if x87_fcom(x_ext, zero) == 0 {
            HALF_PI_BITS
        } else {
            THREE_HALVES_PI_BITS
        }
    } else {
        let ratio_bits = x87_fdiv(x_ext, y_ext).store32();
        let ratio = f64::from(f32::from_bits(x87_quiet_bits(ratio_bits)));
        let mut bits = X87Ext::load64(ratio.atan()).store32();
        if x87_fcom(y_ext, zero) == X87_STATUS_C0 {
            bits = x87_fadd(
                X87Ext::load32(bits),
                X87Ext::load64(f64::from_bits(DOUBLE_PI_BITS)),
            )
            .store32();
        }
        bits
    };
    Ret {
        st0: f64::from(f32::from_bits(x87_quiet_bits(angle_bits))),
        ..Ret::default()
    }
}
