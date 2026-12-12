//! A port-added point in the frame's draw (not in the original): the world is in the scene target
//! and nothing after it is yet. The world frames (`00870bd0`, and `00870a00`, its variant with the
//! shadow scene node's byte +0x131 set) reach it right after their call of the world pass
//! (`00873200`: the opaque and alpha-tested world, the player's body in third person, the sky),
//! before the water and refraction passes and the rest of the draw (`00875110`: the first-person
//! arms and weapon), the image-space (HDR) step, the HUD and the menus. It is there in first and
//! third person alike: in third person the first-person node is culled and the frame skips the rest
//! of the draw, and the game's depth-only clear before the arms with it (a recording has none in
//! third person, measure/newlight/zclears-views.txt).
//!
//! The new lighting (`d3d9_wgpu::scene_light`, off by default) is the one user:
//! `engine_platform::d3d9real::want_lighting_switch` installs [`install`]'s function on every
//! Vulkan run, whatever the start (the player can switch the lighting while playing), and
//! `want_scene_light` with the ambient occlusion on elsewhere; it records the frame's camera for
//! the backend only while the frame has the ambient occlusion on. Not installed (elsewhere, the
//! lighting off): [`world_drawn`] is one load and a branch, and nothing is read or recorded.

use crate::Engine;
use std::sync::OnceLock;

static HOOK: OnceLock<fn(&mut Engine)> = OnceLock::new();

/// Runs `f` at [`world_drawn`] from now on, in every engine of the run (the first call wins).
pub fn install(f: fn(&mut Engine)) {
    let _ = HOOK.set(f);
}

/// The world is drawn (see the module): the installed function, if any.
#[inline]
pub fn world_drawn(e: &mut Engine) {
    if let Some(f) = HOOK.get() {
        f(e);
    }
}

static DEPTH_CLEAR_SKIPPED: OnceLock<fn(&mut Engine)> = OnceLock::new();

/// Runs `f` at [`depth_clear_skipped`] from now on, in every engine of the run (the first call
/// wins).
pub fn install_depth_clear_skipped(f: fn(&mut Engine)) {
    let _ = DEPTH_CLEAR_SKIPPED.set(f);
}

/// A second port-added point: the game's depth-only clear before the first-person arms (the
/// rest of the draw's `0x7148C0` call at `0x8751C6`) is skipped, as JIP's `ToggleDepthClear 0`
/// asks. The clear is where the platform marks the world as drawn for the new lighting and the
/// sun shadows (the frame's camera and sun recorded; draws after it neither cast nor take the
/// sun's shadows), so the frame calls this in its place and the mark stays. Not installed (the
/// lighting and the shadows off): one load and a branch.
#[inline]
pub fn depth_clear_skipped(e: &mut Engine) {
    if let Some(f) = DEPTH_CLEAR_SKIPPED.get() {
        f(e);
    }
}

static INTERFACE_STARTS: OnceLock<fn(&mut Engine)> = OnceLock::new();

/// Runs `f` at [`interface_starts`] from now on, in every engine of the run (the first call wins).
pub fn install_interface_starts(f: fn(&mut Engine)) {
    let _ = INTERFACE_STARTS.set(f);
}

/// A third port-added point (nv-rs#609, the pass slot before the interface): the frame
/// (`0086ff70`) has drawn its world or menu frame and the game's image space (the effect chain,
/// `00b55ac0`, its HDR step with it) and is about to draw the HUD and the menus
/// (`Interface::Click`, `007028b0`, call site `00870417`). The picture there is the finished 3D
/// frame without the interface (docs/fork/GRAPHICS.md, "Pass slots"). Not installed: one load and
/// a branch.
#[inline]
pub fn interface_starts(e: &mut Engine) {
    if let Some(f) = INTERFACE_STARTS.get() {
        f(e);
    }
}

/// Whether a function is installed at [`interface_starts`].
pub fn interface_starts_installed() -> bool {
    INTERFACE_STARTS.get().is_some()
}

static HDR_COMBINE: OnceLock<fn(&mut Engine, HdrCombine)> = OnceLock::new();

/// Where [`hdr_combine`] is called: right before the HDR step's last pass, or right after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HdrCombine {
    /// The pass is next; `alpha_mask` is the byte `012005a2` that chose its shader (sub-effect 4,
    /// `ISHDRBLENDINSHADERCINAM`, over 3, `ISHDRBLENDINSHADERCIN`).
    Starts { alpha_mask: bool },
    /// The pass is drawn.
    Ends,
}

/// Runs `f` at [`hdr_combine`] from now on, in every engine of the run (the first call wins).
pub fn install_hdr_combine(f: fn(&mut Engine, HdrCombine)) {
    let _ = HDR_COMBINE.set(f);
}

/// A fourth port-added point (the HDR seam, docs/fork/GRAPHICS.md "Pass slots"): the HDR
/// image-space step (`ImageSpaceEffectHDR::Render`, `00badb90`) has made its bloom and adapted
/// light and its last pass, the one that combines the scene, the bloom and the adapted light into
/// the chain's target and grades it (the cinematic values), is next ([`HdrCombine::Starts`]) or
/// drawn ([`HdrCombine::Ends`]). The tone curve and the bloom's strength are in that pass. Not
/// installed: one load and a branch.
#[inline]
pub fn hdr_combine(e: &mut Engine, at: HdrCombine) {
    if let Some(f) = HDR_COMBINE.get() {
        f(e, at);
    }
}

/// Whether a function is installed at [`hdr_combine`].
pub fn hdr_combine_installed() -> bool {
    HDR_COMBINE.get().is_some()
}

/// Whether a function is installed at [`world_drawn`] (the platform's tests of what installs it).
pub fn world_drawn_installed() -> bool {
    HOOK.get().is_some()
}

/// Whether a function is installed at [`depth_clear_skipped`] (the platform's tests of what
/// installs it).
pub fn depth_clear_skipped_installed() -> bool {
    DEPTH_CLEAR_SKIPPED.get().is_some()
}
