// SPDX-License-Identifier: GPL-3.0-only
//! The engine's graphics modules as data, and its built-in presets (`presets/*.toml`).
//!
//! The schemas live here, not with the code that applies them, so a program that edits the
//! settings (raul) reads them without linking the engine. The engine's side (`host::gfx`) holds a
//! test that every module here is applied and nothing else is.

use crate::schema::{Applies, Choice, Input, Insertion, Kind, ModuleSpec, Owns, Setting};
use crate::settings::{Preset, Presets, SettingsFile};

static AO_QUALITY: [Choice; 3] = [
    Choice {
        id: "low",
        label: "Low",
    },
    Choice {
        id: "medium",
        label: "Medium",
    },
    Choice {
        id: "high",
        label: "High",
    },
];

/// Ambient occlusion: the port's GTAO step (`d3d9_wgpu::scene_light`).
pub static AO: ModuleSpec = ModuleSpec {
    id: "ao",
    label: "Ambient occlusion",
    help: "A soft shade in corners, creases and where things meet the ground. Not in the original game. Vulkan only.",
    settings: &[
        Setting {
            key: "enabled",
            label: "Ambient occlusion",
            help: "On: the shade is drawn. Off: the original's lighting.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: false },
        },
        Setting {
            key: "quality",
            label: "Quality",
            help: "How many directions and steps each pixel searches: low 1 by 4, medium 2 by 4, high 3 by 6. Higher is smoother and costs more.",
            applies: Applies::Live,
            kind: Kind::Choice { options: &AO_QUALITY, default: "medium" },
        },
        Setting {
            key: "strength",
            label: "Strength",
            help: "How dark the shade is, from 0.1 (faint) to 1.0 (all of it).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.1, max: 1.0, step: 0.05, default: 0.7 },
        },
    ],
    owns: &[
        Owns::Switch("NV_AO"),
        Owns::Switch("NV_AO_STRENGTH"),
        Owns::Pass { name: "gtao", at: Insertion::AfterWorld, reads: &[Input::Colour, Input::Depth] },
    ],
    cost: "docs/fork/GRAPHICS.md, ambient occlusion",
};

static SHADOW_QUALITY: [Choice; 3] = [
    Choice {
        id: "low",
        label: "Low",
    },
    Choice {
        id: "medium",
        label: "Medium",
    },
    Choice {
        id: "high",
        label: "High",
    },
];

/// Cascaded sun shadows (`d3d9_wgpu::sun_shadow`).
pub static SHADOWS: ModuleSpec = ModuleSpec {
    id: "shadows",
    label: "Sun shadows",
    help: "Objects cast shadows from the game's sun and moon light, out to about 140 m. Not in the original game. Vulkan only.",
    settings: &[
        Setting {
            key: "enabled",
            label: "Sun shadows",
            help: "On: the world casts sun and moon shadows. Off: the original's shadows.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: false },
        },
        Setting {
            key: "quality",
            label: "Quality",
            help: "The size of each of the four shadow maps: low 1024, medium 2048, high 4096 pixels. Higher is sharper and costs more memory and time.",
            applies: Applies::NextStart,
            kind: Kind::Choice { options: &SHADOW_QUALITY, default: "medium" },
        },
        Setting {
            key: "characters",
            label: "Characters cast",
            help: "People, creatures and you in third person cast sun shadows too, in place of the game's own character shadows.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: true },
        },
        Setting {
            key: "light_from_sky",
            label: "Light from the sky",
            help: "The shadows point away from the sun disc by day and the moon by night. Off: the original's sun light direction.",
            applies: Applies::NextStart,
            kind: Kind::Toggle { default: true },
        },
    ],
    owns: &[
        Owns::Switch("NV_SUN_SHADOWS"),
        Owns::Switch("NV_SUN_SHADOWS_CHARACTERS"),
        Owns::Switch("NV_SUN_LIGHT_FROM_SKY"),
        Owns::Pass { name: "sun shadow maps", at: Insertion::AfterWorld, reads: &[Input::Colour, Input::Depth] },
    ],
    cost: "docs/fork/GRAPHICS.md, sun shadows",
};

/// The game's own light, rebalanced (nv-rs#768): its ambient fill (`engine::sky_sun::AmbientShare`).
pub static LIGHT: ModuleSpec = ModuleSpec {
    id: "light",
    label: "Light balance",
    help: "How much of the game's flat fill light (its ambient colour) reaches surfaces. The original lifts everything by it; with ambient occlusion, sun shadows and the light from the sky less of it keeps the picture from washing out.",
    settings: &[
        Setting {
            key: "ambient_exterior",
            label: "Fill light outdoors",
            help: "The share of the weather's ambient colour, from 0 (none: only the sun, the moon and lamps light) to 1 (the original).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 1.0 },
        },
        Setting {
            key: "ambient_interior",
            label: "Fill light indoors",
            help: "The share of the cell's ambient colour, from 0 (none: only the cell's directional light and lamps light) to 1 (the original).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 1.0 },
        },
        Setting {
            key: "ambient_night",
            label: "Fill light at night",
            help: "The share of the weather's ambient colour at night, from 0 to 1 (the original).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 1.0 },
        },
        Setting {
            key: "sun",
            label: "Sunlight",
            help: "The share of the sun's direct light by day, from 0.3 to 1 (the original).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.3, max: 1.0, step: 0.05, default: 1.0 },
        },
        Setting {
            key: "moon",
            label: "Moonlight",
            help: "The share of the moon's direct light at night, from 0.3 to 1 (the original).",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.3, max: 1.0, step: 0.05, default: 1.0 },
        },
        Setting {
            key: "sky_dome",
            label: "Light from the sky dome",
            help: "How much of the fill light follows the sky: faces toward the sky take its colour, faces toward the ground the warm bounce, in shadow too. 0 is the game's flat light. Needs sun shadows.",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
        },
        Setting {
            key: "shade_fill",
            label: "Light in the shade",
            help: "How much more of the sky's light reaches surfaces the sun or moon does not: shadows and walls turned away get lighter, sunlit surfaces stay as they are. Needs the light from the sky dome.",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 2.0, step: 0.05, default: 0.0 },
        },
        Setting {
            key: "moon_max_height",
            label: "Highest moon",
            help: "How high the moon climbs, in degrees above the horizon. The drawn moon and its light move together. 90 is the game's own path. Needs the light from the sun and moon discs.",
            applies: Applies::Live,
            kind: Kind::Slider { min: 15.0, max: 90.0, step: 5.0, default: 90.0 },
        },
        Setting {
            key: "moon_specular",
            label: "Moon highlight",
            help: "How strongly glossy materials catch the moon, from 0 (none) to 8; 1 is the game's. It follows the moon's direction and phase, so a new moon gives none. Needs the light from the sky dome and from the sun and moon discs.",
            applies: Applies::Live,
            kind: Kind::Slider { min: 0.0, max: 8.0, step: 0.25, default: 1.0 },
        },
        Setting {
            key: "lamp_distance",
            label: "Lamp light distance",
            help: "How far away lamps, street lights and lit signs still light their surroundings, as a multiple of the game's light fade distance (the Options menu's light fade). 1 is the game's; higher shows the pools of light further off at some cost per lamp.",
            applies: Applies::Live,
            kind: Kind::Slider { min: 1.0, max: 16.0, step: 0.5, default: 1.0 },
        },
        Setting {
            key: "land_lights",
            label: "More lights on the ground",
            help: "The game lights each 2048-unit square of land with the sun and three point lights, the first three of its list, so a lamp or fire past the third leaves the ground it stands on dark. On, the lights past the third (up to nine more) are drawn in extra passes added to the picture. Off is the game's three.",
            applies: Applies::Live,
            kind: Kind::Toggle { default: false },
        },
        Setting {
            key: "far_lights",
            label: "Far lights at night",
            help: "Shows the small light points a far-view tool may put into the far view where the lamps of the world stand: only at night, fading in over the sunset and out over the sunrise. Off, such points are never drawn (the game's far view). Needs a far view made with light points.",
            applies: Applies::Live,
            kind: Kind::Toggle { default: false },
        },
    ],
    owns: &[
        Owns::GameValue("the moons' path across the sky (only below the game's own height)"),
        Owns::GameValue("the sun light's direct colours outdoors"),
        Owns::GameValue("the weather's ambient colour as the sun light hands it to the shaders (outdoors)"),
        Owns::GameValue("the cell's ambient colour as the cell's light hands it to the shaders (indoors)"),
        Owns::GameValue("the distance at which lamps fade out (the light fade setting, scaled)"),
        Owns::GameValue("whether a far-view block's light-point shape (marked FarLights) is drawn"),
    ],
    cost: "docs/fork/GRAPHICS.md, light balance",
};

static ANISOTROPY: [Choice; 5] = [
    Choice {
        id: "game",
        label: "The game's",
    },
    Choice {
        id: "x2",
        label: "2x",
    },
    Choice {
        id: "x4",
        label: "4x",
    },
    Choice {
        id: "x8",
        label: "8x",
    },
    Choice {
        id: "x16",
        label: "16x",
    },
];

/// Texture filtering (nv-rs#829): anisotropic filtering forced on the game's samplers
/// (`d3d9_wgpu::state::forced_anisotropy`), as DXVK's `d3d9.samplerAnisotropy` does.
pub static TEXTURES: ModuleSpec = ModuleSpec {
    id: "textures",
    label: "Textures",
    help: "How textures are filtered. The game filters them anisotropically at the level of its own setting (iMaxAnisotropy in FalloutPrefs.ini: 8 when unset and at High, 1 at Low and Medium); at 1, ground and roads blur at grazing angles.",
    settings: &[Setting {
        key: "anisotropy",
        label: "Anisotropic filtering",
        help: "Keeps ground, roads and walls sharp when seen at a shallow angle. The game's: as the game sets each texture. 2x to 16x: at least that level on every mipmapped texture that is filtered, whatever the game's setting; higher is sharper and costs a little more.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &ANISOTROPY, default: "game" },
    }, Setting {
        key: "precise_targets",
        label: "Precise render targets",
        help: "Keeps the game's 8-bit colour render targets in 16 bits per channel (still clamped to 0..1 like the game's): smooth gradients (night sky, fog, dark rooms) show fewer bands. Costs video memory (twice the bytes for those targets) and some bandwidth.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "precise_depth",
        label: "Precise depth",
        help: "Keeps the game's 24-bit depth in 32-bit float on every card, as DXVK's d3d9.useD32forD24 does: far land, roads and LOD seams that flicker against each other (z-fighting) on cards with true 24-bit depth flicker less, and the same on every card. Changes nothing on cards whose 24-bit depth is already 32-bit float (most AMD cards, Apple). Costs some video memory and bandwidth for the depth surfaces.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "dither",
        label: "Smooth last step (dither)",
        help: "Keeps the frame in 16 bits per channel until it is shown, then spreads each colour between two 8-bit steps into a fine fixed grain instead of a hard band: removes the visible bands in the night sky, fog and dark rooms. Colours already on an 8-bit step (menus, the HUD) stay exactly as they were. Costs one small pass per frame and twice the video memory of the back buffer.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }],
    owns: &[
        Owns::GameValue("the texture samplers' filtering (minification and anisotropy)"),
        Owns::GameValue("the format of the game's 8-bit colour render targets (A8R8G8B8, X8R8G8B8)"),
        Owns::GameValue("the format of the game's 24-bit depth surfaces (D24X8, D24S8, INTZ)"),
        Owns::GameValue("the format of the back buffers and how they become the 8-bit frame shown"),
    ],
    cost: "docs/fork/GRAPHICS.md, textures",
};

static PLACED_REFLECTIONS: [Choice; 3] = [
    Choice {
        id: "game",
        label: "Sky only (original)",
    },
    Choice {
        id: "low",
        label: "Far land",
    },
    Choice {
        id: "high",
        label: "Far land and nearby",
    },
];

/// Water (nv-rs#844): what the game's water reflects.
pub static WATER: ModuleSpec = ModuleSpec {
    id: "water",
    label: "Water",
    help: "What lakes and rivers mirror. The original mirrors the land only in water at the world's own water level; lakes and rivers placed at another height (Lake Mead, the Colorado) mirror the sky alone.",
    settings: &[Setting {
        key: "placed_reflections",
        label: "Lakes and rivers reflect",
        help: "Sky only: the original. Far land: lakes and rivers away from the world's water level mirror the sky and the far hills, built and objects the water's type names, through the game's own reflection of a water group. Far land and nearby: also the land, buildings and objects near the water; costs most.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &PLACED_REFLECTIONS, default: "game" },
    }],
    owns: &[Owns::GameValue(
        "the reflection outdoor water away from the world's water level draws (the game's sky reflection, or its own reflection of the water group)",
    )],
    cost: "docs/fork/GRAPHICS.md, water",
};

static TONEMAP: [Choice; 4] = [
    Choice {
        id: "game",
        label: "None (original)",
    },
    Choice {
        id: "neutral",
        label: "Neutral",
    },
    Choice {
        id: "aces",
        label: "ACES film",
    },
    Choice {
        id: "reinhard",
        label: "Reinhard",
    },
];

/// The port's picture steps on the finished frame (`d3d9_wgpu::present_fx`), at the present.
pub static POST: ModuleSpec = ModuleSpec {
    id: "post",
    label: "Picture",
    help: "Steps on the finished frame before it is shown. Not in the original game; every one at 0 shows the game's frame exactly. They run after the game's own image space and before its HUD and menus; where a frame does not allow that (a loading screen), on the frame with them.",
    settings: &[Setting {
        key: "sharpen",
        label: "Sharpening",
        help: "Contrast-adaptive sharpening (AMD's CAS): soft detail gains, hard edges do not ring. 0 is the game's picture; 0.3 to 0.5 restores what anti-aliasing and the game's blur take; 1 is the most.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    }, Setting {
        key: "exposure",
        label: "Exposure",
        help: "Brighter or darker, in stops of light: +1 doubles the light of every pixel, -1 halves it. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: -2.0, max: 2.0, step: 0.1, default: 0.0 },
    }, Setting {
        key: "warmth",
        label: "Warmth",
        help: "Tilts the colours toward orange (above 0) or blue (below 0), up to a tenth more red and a tenth less blue. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: -1.0, max: 1.0, step: 0.05, default: 0.0 },
    }, Setting {
        key: "saturation",
        label: "Saturation",
        help: "How colourful the picture is: 0 is grey, 2 twice the game's colour. Brightness stays. 1 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 2.0, step: 0.05, default: 1.0 },
    }, Setting {
        key: "contrast",
        label: "Contrast",
        help: "Spreads the tones away from middle grey (above 1) or toward it (below 1). 1 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.5, max: 1.5, step: 0.05, default: 1.0 },
    }, Setting {
        key: "vignette",
        label: "Vignette",
        help: "Darkens the picture toward its corners, as a camera lens does: the middle stays, the corners lose up to half their light at 1. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    }, Setting {
        key: "grain",
        label: "Film grain",
        help: "A fine grain that changes every frame, strongest in the middle tones; black and white stay clean. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    }, Setting {
        key: "chromatic",
        label: "Lens fringe",
        help: "Colour fringes toward the edges, as a cheap camera lens shows: red spreads outward, blue inward; the middle stays sharp. At 1 a corner shows about 8 pixels of fringe at 2560 wide. 0 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 1.0, step: 0.05, default: 0.0 },
    }, Setting {
        key: "smaa",
        label: "SMAA anti-aliasing",
        help: "Smooths the stair steps along edges the game's anti-aliasing leaves (SMAA 1x, without its diagonal search): low and medium find strong edges over short runs, high and ultra fainter ones over longer runs and keep sharp corners. Off is the game's frame.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &SMAA, default: "off" },
    }, Setting {
        key: "tonemap",
        label: "Tone curve",
        help: "How the game's bright light becomes the screen's colours. The original has none: everything above white is cut off, so a bright sky or lamp turns into flat white. Neutral (Khronos PBR Neutral) keeps colours as they are up to three quarters of white and rolls brighter ones off toward white; ACES gives a film look, darker shadows and a soft roll-off; Reinhard compresses every tone and looks flatter and darker. Needs the game's HDR on.",
        applies: Applies::Live,
        kind: Kind::Choice { options: &TONEMAP, default: "game" },
    }, Setting {
        key: "bloom",
        label: "Bloom strength",
        help: "How strongly bright light glows over its surroundings, as a multiple of the game's bloom: 0 takes the glow away, 2 doubles it. 1 is the game's. Needs the game's HDR on.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 3.0, step: 0.05, default: 1.0 },
    }],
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

/// The world's look as the game works it out (nv-rs#544): game values, no pass.
pub static WORLD: ModuleSpec = ModuleSpec {
    id: "world",
    label: "World",
    help: "Values of the world the game works out each frame, scaled. The original's at 1.",
    settings: &[Setting {
        key: "fog",
        label: "Fog distance",
        help: "How far off the fog lies, as a multiple of the distances the weather (outdoors) or the cell (indoors) gives: 2 puts the fog twice as far, so far hills and buildings keep their colour; below 1 the fog comes closer. Water fog under water is the game's. 1 is the game's.",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.25, max: 8.0, step: 0.25, default: 1.0 },
    }],
    owns: &[Owns::GameValue(
        "the fog's near and far distances the sky works out each frame (not the water's)",
    )],
    cost: "docs/fork/GRAPHICS.md, world",
};

static SMAA: [Choice; 5] = [
    Choice {
        id: "off",
        label: "Off",
    },
    Choice {
        id: "low",
        label: "Low",
    },
    Choice {
        id: "medium",
        label: "Medium",
    },
    Choice {
        id: "high",
        label: "High",
    },
    Choice {
        id: "ultra",
        label: "Ultra",
    },
];

static VSYNC: [Choice; 4] = [
    Choice {
        id: "game",
        label: "The game's",
    },
    Choice {
        id: "on",
        label: "On",
    },
    Choice {
        id: "fast",
        label: "Fast",
    },
    Choice {
        id: "off",
        label: "Off",
    },
];

/// How frames reach the display (nv-rs#833): the present mode (`d3d9_wgpu::vsync`) and the
/// frame limit (the uncapped step's, `host::uncap`).
pub static DISPLAY: ModuleSpec = ModuleSpec {
    id: "display",
    label: "Display",
    help: "How frames reach the screen: vertical sync and a frame limit. The picture is not changed.",
    settings: &[Setting {
        key: "vsync",
        label: "Vertical sync",
        help: "The game's: as the game's present interval and NV_PRESENT choose (on other systems than Windows the newest frame at each refresh). On: wait for each refresh, no tearing. Fast: the newest finished frame at each refresh, no tearing and the game not held back (On where the display lacks it). Off: each frame at once, may tear, the lowest latency.",
        applies: Applies::NextStart,
        kind: Kind::Choice { options: &VSYNC, default: "game" },
    }, Setting {
        key: "frame_limit",
        label: "Frame limit",
        help: "Frames a second at most, 0 for none. Set here, it replaces the run's own limit (iFrameLimit in Fallout.ini's [nv-rs Display], NV_FPS_LIMIT). Needs the fixes preset (the vanilla preset keeps the game's own pacing).",
        applies: Applies::Live,
        kind: Kind::Slider { min: 0.0, max: 360.0, step: 1.0, default: 0.0 },
    }],
    owns: &[
        Owns::Switch("NV_PRESENT"),
        Owns::Switch("NV_FPS_LIMIT"),
    ],
    cost: "docs/fork/GRAPHICS.md, display",
};

/// Shaders (nv-rs#524): where the game's shaders come from.
pub static SHADERS: ModuleSpec = ModuleSpec {
    id: "shaders",
    label: "Shaders",
    help: "Where the game's shaders come from. The original takes every shader from its shader package; shader packs (Vanilla Plus shaders, LOD Flicker Fix and others) ship replacements in Data\\Shaders\\Loose that the NVSE plugin Shader Loader puts first.",
    settings: &[Setting {
        key: "loose",
        label: "Loose shaders (Shader Loader)",
        help: "Uses a shader pack's replacement shaders from Data\\Shaders\\Loose before the shader package's, by name, as Shader Loader does. Turn it on when a mod needs Shader Loader; with no loose shaders installed it changes nothing.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }, Setting {
        key: "reversed_depth",
        label: "Reversed depth (LOD Flicker Fix)",
        help: "Turns the depth range round, the far plane at 0 and the near plane at 1, as the NVSE plugin LOD Flicker Fix does, so distant land and far objects no longer flicker against each other. Needs the LOD Flicker Fix pack's shaders and loose shaders on; without loose shaders it is not used.",
        applies: Applies::NextStart,
        kind: Kind::Toggle { default: false },
    }],
    owns: &[
        Owns::GameValue("the bytes each named shader of the shader package is made from"),
        Owns::GameValue(
            "the renderer's depth clear value, depth bias, depth function and the projection's depth terms",
        ),
    ],
    cost: "docs/fork/GRAPHICS.md, shaders",
};

/// The engine's modules, in the order the overlay shows them.
pub fn specs() -> Vec<&'static ModuleSpec> {
    vec![
        &AO, &SHADOWS, &LIGHT, &WATER, &WORLD, &TEXTURES, &POST, &DISPLAY, &SHADERS,
    ]
}

/// The built-in presets' files: id, label, text.
pub const PRESET_FILES: [(&str, &str, &str); 2] = [
    ("modern", "Modern", include_str!("../presets/modern.toml")),
    (
        "performance",
        "Performance",
        include_str!("../presets/performance.toml"),
    ),
];

/// `original`, then the built-in presets.
pub fn presets() -> Presets {
    Presets::new(
        PRESET_FILES
            .iter()
            .map(|(id, label, text)| Preset {
                id: id.to_string(),
                label: label.to_string(),
                file: SettingsFile::parse(text),
            })
            .collect(),
    )
    .expect("the built-in presets have distinct names")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{resolve, Inputs, Place};

    #[test]
    fn the_modules_pass_the_check() {
        crate::schema::check(&specs()).unwrap();
    }

    #[test]
    fn every_preset_file_is_read_without_a_note_and_uses_only_known_settings() {
        let specs = specs();
        let presets = presets();
        for (id, ..) in PRESET_FILES {
            let p = presets.get(id).unwrap();
            assert!(p.file.notes.is_empty(), "{id}: {:?}", p.file.notes);
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides: None,
                },
                &Place::default(),
            );
            assert_eq!(r.preset, id);
            assert!(r.notes.is_empty(), "{id}: {:?}", r.notes);
            assert!(!r.is_original(), "{id} changes something");
        }
    }

    #[test]
    fn original_is_every_module_off() {
        let specs = specs();
        let presets = presets();
        let r = resolve(
            &Inputs {
                specs: &specs,
                presets: &presets,
                file: None,
                override_preset: None,
                overrides: None,
            },
            &Place::default(),
        );
        assert_eq!(r.preset, "original");
        assert!(r.is_original());
        assert!(!r.module("ao").unwrap().toggle("enabled"));
        assert!(!r.module("shadows").unwrap().toggle("enabled"));
    }

    /// nv-rs#911: under `modern` a lamp keeps lighting its ground out to the loaded cells. At the
    /// game's default light fade (start 1000 units) the 5x5 loaded cells end about 14,500 units from
    /// the middle cell's centre on the diagonal; `modern` must not start the fade nearer than that.
    /// `original` and `performance` keep the game's fade.
    #[test]
    fn modern_lamps_light_their_ground_out_to_the_loaded_cells() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::NIGHT_LIGHT]);
        let specs = specs();
        let presets = presets();
        let distance = |id: &str| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides: None,
                },
                &Place::default(),
            )
            .module("light")
            .unwrap()
            .slider("lamp_distance")
        };
        let (game_start, loaded_reach) = (1000.0, 14_500.0);
        assert!(distance("modern") * game_start >= loaded_reach, "modern");
        assert_eq!(distance("original"), 1.0);
        assert_eq!(distance("performance"), 1.0);
    }

    /// nv-rs#912: the game lights a land quad with three point lights (`AddLandscapePasses_2x`,
    /// `00bdf3e0`); `modern` draws the rest in extra passes (`light.land_lights`), the others keep
    /// the game's three, and a value set in a file or a scripted run wins over the preset.
    #[test]
    fn modern_lights_the_ground_with_the_lights_past_the_third() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::POINT_LIGHTS]);
        let specs = specs();
        let presets = presets();
        let land_lights = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("light")
            .unwrap()
            .toggle("land_lights")
        };
        assert!(land_lights("modern", None));
        assert!(!land_lights("original", None));
        assert!(!land_lights("performance", None));
        assert!(!land_lights("modern", Some("light.land_lights=false")));
        assert!(land_lights("original", Some("light.land_lights=true")));
    }

    /// `post.sharpen` (nv-rs#643): 0 draws the game's frame and is every preset's; a value set on
    /// top of a preset is taken.
    #[test]
    fn sharpening_is_the_game_s_picture_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::SHARPEN]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("post")
            .unwrap()
            .slider("sharpen")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 0.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.sharpen=0.4").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.4);
        let over = SettingsFile::parse_overrides("post.sharpen=3").unwrap();
        assert_eq!(at("original", Some(&over)), 1.0, "clamped to the range");
    }

    /// The colour grade (nv-rs#665): every preset keeps the game's colours; values set are taken.
    #[test]
    fn the_colour_grade_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::COLOR_GRADE]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            );
            let m = r.module("post").unwrap();
            ["exposure", "warmth", "saturation", "contrast"].map(|k| m.slider(k))
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), [0.0, 0.0, 1.0, 1.0], "{id}");
        }
        let set = SettingsFile::parse_overrides(
            "post.exposure=0.5,post.warmth=-0.2,post.saturation=1.2,post.contrast=0.9",
        )
        .unwrap();
        assert_eq!(at("modern", Some(&set)), [0.5, -0.2, 1.2, 0.9]);
    }

    /// nv-rs#831: `textures.precise_depth` keeps the game's depth formats under every preset (it
    /// costs memory and changes nothing on many cards); only a choice turns it on.
    #[test]
    fn depth_stays_as_the_game_makes_it_unless_precise_depth_is_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::FAR_BEHAVE]);
        let specs = specs();
        let presets = presets();
        let precise_depth = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("textures")
            .unwrap()
            .toggle("precise_depth")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!precise_depth(preset, None), "{preset}");
        }
        assert!(precise_depth(
            "original",
            Some("textures.precise_depth=true")
        ));
    }

    /// The film effects: every preset keeps the game's picture; values set are taken.
    #[test]
    fn the_film_effects_are_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::CINEMATIC]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            );
            let m = r.module("post").unwrap();
            [m.slider("vignette"), m.slider("grain")]
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), [0.0, 0.0], "{id}");
        }
        let set = SettingsFile::parse_overrides("post.vignette=0.3,post.grain=0.2").unwrap();
        assert_eq!(at("modern", Some(&set)), [0.3, 0.2]);
    }

    /// The lens fringe: every preset keeps the game's picture; a value set is taken.
    #[test]
    fn the_lens_fringe_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::LENS]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("post")
            .unwrap()
            .slider("chromatic")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 0.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.chromatic=0.4").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.4);
    }

    /// `display.vsync` and `display.frame_limit` (nv-rs#833): every preset keeps the game's present
    /// mode and the run's own frame limit; values set are taken.
    #[test]
    fn the_display_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[
            fork_catalogue::ids::gfx::features::PRESENT_MODE,
            fork_catalogue::ids::gfx::features::FRAME_PACING,
        ]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            );
            let m = r.module("display").unwrap();
            (m.choice("vsync").to_string(), m.slider("frame_limit"))
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), ("game".to_string(), 0.0), "{id}");
        }
        let set =
            SettingsFile::parse_overrides("display.vsync=fast,display.frame_limit=141").unwrap();
        assert_eq!(at("modern", Some(&set)), ("fast".to_string(), 141.0));
    }

    /// `post.smaa` (nv-rs#615): every preset keeps the game's frame; a level set is taken.
    #[test]
    fn smaa_is_the_game_s_frame_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::AA]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("post")
            .unwrap()
            .choice("smaa")
            .to_string()
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), "off", "{id}");
        }
        let set = SettingsFile::parse_overrides("post.smaa=high").unwrap();
        assert_eq!(at("modern", Some(&set)), "high");
    }

    /// `post.tonemap` (nv-rs#715): every preset keeps the game's HDR pass; a curve set is taken.
    /// `modern` too: measured on the GPU, every curve moves mid-grey by more than four steps an eye
    /// sees (`neutral`: 8-bit 128 to 117; docs/fork/GRAPHICS.md, Picture, and `d3d9_wgpu`'s
    /// `every_curve_keeps_the_highlights_and_moves_mid_grey_visibly`).
    #[test]
    fn the_tone_curve_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::HDR_TONEMAP]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("post")
            .unwrap()
            .choice("tonemap")
            .to_string()
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), "game", "{id}");
        }
        let set = SettingsFile::parse_overrides("post.tonemap=neutral").unwrap();
        assert_eq!(at("modern", Some(&set)), "neutral");
        // The choices are the curves the seam knows, in its order.
        let ids: Vec<&str> = TONEMAP.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["game", "neutral", "aces", "reinhard"]);
    }

    /// `post.bloom` (nv-rs#635): every preset keeps the game's bloom; a strength set is taken.
    #[test]
    fn the_bloom_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::BLOOM]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("post")
            .unwrap()
            .slider("bloom")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 1.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("post.bloom=0.5").unwrap();
        assert_eq!(at("modern", Some(&set)), 0.5);
    }

    /// `world.fog` (nv-rs#544): every preset keeps the game's fog distances; a value set is taken.
    #[test]
    fn the_fog_is_the_game_s_unless_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::FOG]);
        let specs = specs();
        let presets = presets();
        let at = |id: &str, overrides: Option<&SettingsFile>| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides,
                },
                &Place::default(),
            )
            .module("world")
            .unwrap()
            .slider("fog")
        };
        for id in ["original", "modern", "performance"] {
            assert_eq!(at(id, None), 1.0, "{id}");
        }
        let set = SettingsFile::parse_overrides("world.fog=2.5").unwrap();
        assert_eq!(at("modern", Some(&set)), 2.5);
    }

    /// nv-rs#524: the loose shaders stay off under every preset (the original takes the package's);
    /// only a choice turns them on.
    #[test]
    fn loose_shaders_are_used_only_when_chosen() {
        fork_catalogue::covers(&[fork_catalogue::ids::gfx::features::SHADER_PATH]);
        let specs = specs();
        let presets = presets();
        let loose = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("shaders")
            .unwrap()
            .toggle("loose")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!loose(preset, None), "{preset}");
        }
        assert!(loose("original", Some("shaders.loose=true")));
    }

    /// nv-rs#533: the reversed depth stays off under every preset (the original's range); only a choice
    /// turns `shaders.reversed_depth` on.
    #[test]
    fn reversed_depth_is_used_only_when_chosen() {
        let specs = specs();
        let presets = presets();
        let reversed = |preset: &str, overrides: Option<&str>| {
            let overrides = overrides.map(|o| SettingsFile::parse_overrides(o).unwrap());
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(preset),
                    overrides: overrides.as_ref(),
                },
                &Place::default(),
            )
            .module("shaders")
            .unwrap()
            .toggle("reversed_depth")
        };
        for preset in ["original", "modern", "performance"] {
            assert!(!reversed(preset, None), "{preset}");
        }
        assert!(reversed("original", Some("shaders.reversed_depth=true")));
    }

    #[test]
    fn the_presets_say_what_they_set() {
        let specs = specs();
        let presets = presets();
        let at = |id: &str| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides: None,
                },
                &Place::default(),
            )
        };
        let modern = at("modern");
        let (ao, sh) = (
            modern.module("ao").unwrap(),
            modern.module("shadows").unwrap(),
        );
        assert!(ao.toggle("enabled") && sh.toggle("enabled"));
        assert_eq!(
            (ao.choice("quality"), sh.choice("quality")),
            ("medium", "medium")
        );
        let perf = at("performance");
        let (ao, sh) = (perf.module("ao").unwrap(), perf.module("shadows").unwrap());
        assert!(ao.toggle("enabled") && !sh.toggle("enabled"));
        assert_eq!(ao.choice("quality"), "low");
        // nv-rs#829: Modern forces 16x anisotropic filtering; the others keep the game's.
        assert_eq!(
            modern.module("textures").unwrap().choice("anisotropy"),
            "x16"
        );
        assert_eq!(
            perf.module("textures").unwrap().choice("anisotropy"),
            "game"
        );
        assert_eq!(
            at("original")
                .module("textures")
                .unwrap()
                .choice("anisotropy"),
            "game"
        );
        // nv-rs#830: Modern shows the frame through the dithered last step; the others keep the
        // game's 8-bit back buffers.
        assert!(modern.module("textures").unwrap().toggle("dither"));
        assert!(!perf.module("textures").unwrap().toggle("dither"));
        assert!(!at("original").module("textures").unwrap().toggle("dither"));
        // Modern shows a far view's light points by night; the others keep the game's far view.
        assert!(modern.module("light").unwrap().toggle("far_lights"));
        for preset in ["original", "performance"] {
            assert!(
                !at(preset).module("light").unwrap().toggle("far_lights"),
                "{preset}"
            );
        }
    }
}
