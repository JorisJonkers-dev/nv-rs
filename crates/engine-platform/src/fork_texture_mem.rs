//! Fork: `IDirect3DDevice9::GetAvailableTextureMem` (device slot 4), which the device model left
//! unregistered (a call stopped the run). The game's own code was not seen calling it; extenders
//! and injected renderers do, to decide how many mip levels to load. The decision behind the
//! answer: docs/fork/MIP-STREAMING.md, "GetAvailableTextureMem".
//!
//! Direct3D 9 documents the answer as an estimate of the available texture memory in bytes,
//! rounded to the megabyte, meant for gross decisions only. Here it is the layer's own budget
//! (`d3d9_wgpu::layer_memory`: `NV_GPU_BUDGET_MB`, else a share of the card) less what the layer
//! has made, or `NV_D3D9_TEXTURE_MEM_MB` less that when set; without either, the most a `UINT`
//! rounded to the megabyte holds. Always rounded down to a whole megabyte and at most
//! `0xFFF00000`, as DXVK's device clamps it (`D3D9DeviceEx::GetAvailableTextureMem`): a 32-bit
//! game that adds to it must not wrap.

use crate::{Engine, Ptr};

/// The most the answer can be: the largest whole megabyte a `UINT` holds.
pub const MOST: u64 = 0xFFF0_0000;

/// The answer for a budget of `limit` bytes (0: none) of which `live` are in use, and the
/// setting's megabytes (`NV_D3D9_TEXTURE_MEM_MB`) when set.
pub fn answer(setting_mb: Option<u64>, layer: Option<(u64, u64)>) -> u32 {
    let (limit, live) = layer.unwrap_or((0, 0));
    let total = match setting_mb {
        Some(mb) => mb.saturating_mul(1 << 20),
        None if limit != 0 => limit,
        None => MOST,
    };
    (total.saturating_sub(live).min(MOST) & !0xF_FFFF) as u32
}

/// `NV_D3D9_TEXTURE_MEM_MB`: a whole number of megabytes; anything else is unset.
pub fn setting(value: Option<&str>) -> Option<u64> {
    value.and_then(|v| v.trim().parse::<u64>().ok())
}

// Platform: replaces D3D9.DLL IDirect3DDevice9::GetAvailableTextureMem (vtable +0x10)
/// `GetAvailableTextureMem()`: [`answer`] for this run.
pub fn get_available_texture_mem(_e: &mut Engine, _this: Ptr) -> u32 {
    let mb = setting(std::env::var("NV_D3D9_TEXTURE_MEM_MB").ok().as_deref());
    answer(mb, d3d9_wgpu::layer_memory())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn the_budget_less_what_is_live_rounded_down_to_a_megabyte() {
        assert_eq!(answer(None, Some((2048 * MB, 0))), (2048 * MB) as u32);
        assert_eq!(
            answer(None, Some((2048 * MB, 300 * MB + 5))),
            (1747 * MB) as u32
        );
        // Over the budget (it refuses then): nothing available, never a wrap.
        assert_eq!(answer(None, Some((100 * MB, 200 * MB))), 0);
    }

    #[test]
    fn a_large_budget_is_clamped_to_the_32_bit_answer() {
        assert_eq!(answer(None, Some((8 << 30, 0))), 0xFFF0_0000);
        assert_eq!(answer(None, Some((8 << 30, 5 << 30))), (3u64 << 30) as u32);
    }

    #[test]
    fn without_a_budget_the_most_less_what_is_live() {
        assert_eq!(answer(None, None), 0xFFF0_0000);
        assert_eq!(
            answer(None, Some((0, 96 * MB))),
            (0xFFF0_0000 - 96 * MB) as u32
        );
    }

    #[test]
    fn the_setting_replaces_the_budget() {
        assert_eq!(
            answer(Some(512), Some((8 << 30, 12 * MB))),
            (500 * MB) as u32
        );
        assert_eq!(answer(Some(512), None), (512 * MB) as u32);
        assert_eq!(answer(Some(1 << 30), None), 0xFFF0_0000);
        assert_eq!(setting(Some(" 768 ")), Some(768));
        assert_eq!(setting(Some("lots")), None);
        assert_eq!(setting(None), None);
    }

    #[test]
    fn the_device_answers_at_slot_4() {
        let mut e = Engine::new();
        crate::d3d9device::register_code(&mut e);
        let code = crate::d3d9device::DEVICE_CODE + 4 * 4;
        assert!(e.is_registered(code), "slot 4 is provided");
    }
}
