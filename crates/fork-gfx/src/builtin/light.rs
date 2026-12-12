// SPDX-License-Identifier: GPL-3.0-only
//! The graphics module `light` (Light balance): its schema, its rows of the graphics atlas and its tests.

use crate::schema::{Applies, Kind, ModuleSpec, Owns, Setting};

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

/// The graphics plan's capabilities this part's settings implement (`crate::atlas`).
pub const ATLAS: &[(&str, &[&str])] = &[
    ("light.lamp_distance", &["night-light"]),
    ("light.land_lights", &["point-lights"]),
];

#[cfg(test)]
mod tests {
    use crate::builtin::{presets, specs};
    use crate::settings::{resolve, Inputs, Place, SettingsFile};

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
}
