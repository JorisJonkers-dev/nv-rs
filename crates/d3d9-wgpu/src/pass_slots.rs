// SPDX-License-Identifier: GPL-3.0-only
//! The port's named pass slots in the game's frame (nv-rs#609; the seams are read in
//! docs/fork/GRAPHICS.md, "Pass slots", nv-rs#610). **Not 1:1 with FalloutNV.exe**: the game has
//! no such points; with nothing wanted in a slot nothing is recorded or drawn.
//!
//! - [`Slot::AfterWorld`]: the world is in the scene target, nothing after it yet
//!   (`engine_core::world_drawn`); the ambient occlusion and the sun shadows run there.
//! - Inside the game's HDR step, its last pass (no slot of this list: the device draws that pass
//!   itself while a tone curve or bloom strength is chosen, [`crate::hdr_combine`]).
//! - [`Slot::BeforeInterface`]: the game's image space (its HDR step with it) has made the finished
//!   3D frame and the HUD and menus are not drawn yet (`engine_core::world_drawn::interface_starts`,
//!   before `Interface::Click` at `00870417`). The platform records [`BEFORE_INTERFACE_STATE`] there
//!   while a step of the slot is wanted ([`wanted`]); the device runs SMAA ([`crate::smaa`]) and the
//!   picture steps ([`crate::present_fx`]) on the bound target when it is the back buffer
//!   ([`fits`]) and writes the result back into it, so the interface is drawn over the stepped
//!   picture.
//! - [`Slot::AtPresent`]: the finished frame with the interface in it. The same steps run here in
//!   a frame whose game never reached the slot before the interface (a loading screen, a target
//!   other than the back buffer bound there): [`at_present`].

/// Where a step of the port's runs in the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    AfterWorld,
    BeforeInterface,
    AtPresent,
}

/// The port's word for the slot before the interface (a `SetTransform` of a number no Direct3D 9
/// transform has, as [`crate::scene_light::STATE`]); its matrix carries nothing.
pub const BEFORE_INTERFACE_STATE: u32 = u32::from_le_bytes(*b"NVUI");

/// Whether a pass of the slot before the interface is wanted now ([`crate::effect_chain`]: SMAA
/// on or a picture step away from its original value). Asked by the platform before it records [`BEFORE_INTERFACE_STATE`], so
/// a run without them records nothing.
pub fn wanted() -> bool {
    crate::effect_chain::wanted(Slot::BeforeInterface)
}

/// Whether the steps can run on the bound targets at the slot before the interface: one colour
/// target, the back buffer, single-sampled. Anything else (the game drew its frame into another
/// target, or a screenshot target is bound) leaves them to the present.
pub fn fits(bound_is_back_buffer: bool, samples: u32, more_targets: bool) -> bool {
    bound_is_back_buffer && samples == 1 && !more_targets
}

/// Which frame the steps ran in before the interface, so a frame runs them once: before the
/// interface where it can, else at its present.
#[derive(Debug, Default)]
pub struct Frames {
    frame: u64,
    ran: Option<u64>,
}

impl Frames {
    /// Whether the steps have not run in this frame yet.
    pub fn open(&self) -> bool {
        self.ran != Some(self.frame)
    }

    /// The steps ran before the interface in this frame.
    pub fn ran_before_interface(&mut self) {
        self.ran = Some(self.frame);
    }

    /// The frame's present: whether the steps run there (they did not run before the
    /// interface); the next frame starts. Asked before the frame count moves on, so a frame
    /// that ran them before the interface does not run them again at its present.
    pub fn present(&mut self) -> bool {
        let run = self.open();
        self.frame += 1;
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_no_direct3d_transform_and_no_other_port_word() {
        // Direct3D 9's transforms are below 512 (world matrices 256..511).
        const { assert!(BEFORE_INTERFACE_STATE > 511) };
        assert_ne!(BEFORE_INTERFACE_STATE, crate::scene_light::STATE);
        assert_ne!(BEFORE_INTERFACE_STATE, crate::scene_light::SWITCH_STATE);
        assert_ne!(BEFORE_INTERFACE_STATE, crate::sun_shadow::STATE);
    }

    #[test]
    fn the_steps_run_before_the_interface_only_on_the_back_buffer() {
        assert!(fits(true, 1, false));
        assert!(!fits(false, 1, false), "another target: the present");
        assert!(!fits(true, 4, false), "multisampled");
        assert!(!fits(true, 1, true), "more colour targets");
    }

    #[test]
    fn a_frame_runs_the_steps_once() {
        let mut f = Frames::default();
        assert!(f.open());
        assert!(f.present(), "not run before the interface: at the present");
        f.ran_before_interface();
        assert!(!f.open(), "ran before the interface in this frame");
        assert!(!f.present(), "so not again at its present");
        assert!(f.open(), "the next frame may run them again");
        assert!(
            f.present(),
            "ran before the interface in the last frame only"
        );
    }
}
