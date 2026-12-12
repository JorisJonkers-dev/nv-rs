// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `post` (Picture): one file per setting (its schema, its atlas rows and its
//! tests); a new setting is a new file here and one line in each list below.

pub mod bloom;
pub mod chromatic;
pub mod contrast;
pub mod exposure;
pub mod grain;
pub mod saturation;
pub mod sharpen;
pub mod smaa;
pub mod tonemap;
pub mod vignette;
pub mod warmth;

use crate::schema::{Input, Insertion, ModuleSpec, Owns};

/// The port's picture steps on the finished frame (`d3d9_wgpu::present_fx`), at the present.
pub static POST: ModuleSpec = ModuleSpec {
    id: "post",
    label: "Picture",
    help: "Steps on the finished frame before it is shown. Not in the original game; every one at 0 shows the game's frame exactly. They run after the game's own image space and before its HUD and menus; where a frame does not allow that (a loading screen), on the frame with them.",
    settings: &[
        sharpen::SETTING,
        exposure::SETTING,
        warmth::SETTING,
        saturation::SETTING,
        contrast::SETTING,
        vignette::SETTING,
        grain::SETTING,
        chromatic::SETTING,
        smaa::SETTING,
        tonemap::SETTING,
        bloom::SETTING,
    ],
    owns: &[
        // The HDR seam: the port draws the HDR step's last pass itself (not a slot of the effect chain).
        Owns::Pass { name: "tone curve", at: Insertion::InHdrStep, reads: &[Input::Colour, Input::Exposure] },
        Owns::Pass { name: "bloom strength", at: Insertion::InHdrStep, reads: &[Input::Colour, Input::Exposure] },
        Owns::Pass { name: "smaa", at: Insertion::BeforeInterface, reads: &[Input::Colour] },
        // Sharpening, colour grading, film effects and the lens fringe: one pass.
        Owns::Pass { name: "picture steps", at: Insertion::BeforeInterface, reads: &[Input::Colour] },
    ],
    cost: "docs/fork/GRAPHICS.md, picture",
};

/// The rows of the graphics atlas of every setting of the module, in the settings' order.
pub const ATLAS: &[&[(&str, &[&str])]] = &[
    sharpen::ATLAS,
    exposure::ATLAS,
    warmth::ATLAS,
    saturation::ATLAS,
    contrast::ATLAS,
    vignette::ATLAS,
    grain::ATLAS,
    chromatic::ATLAS,
    smaa::ATLAS,
    tonemap::ATLAS,
    bloom::ATLAS,
];
