// SPDX-License-Identifier: GPL-3.0-only
//! The graphics settings at start (nv-rs#592, ADR-0019): the profile's settings file
//! (`fork_gfx::FILE_NAME` beside the run's `Fallout.ini`, read in a launcher's play run only),
//! `NV_GFX_FILE` (a file named for any run), `NV_GFX_PRESET` and `NV_GFX` (a scripted run's preset
//! and values), resolved with the built-in modules and presets (`fork_gfx::builtin`) and applied to
//! the run's choice of the switches they own.
//!
//! A module whose value comes from nowhere (every value its original) leaves the run's choice as the
//! older keys made it (`[nv-rs Display] bAmbientOcclusion`, `NV_AO`, ...): with no file, no preset
//! and no `NV_GFX` nothing here changes anything.

use crate::fixes::Choice;
use engine::sky_sun::AmbientShares;
use fork_gfx::{builtin, resolve, Inputs, Place, Resolved, SettingsFile, Source};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Names a settings file for any run (also a scripted one): read instead of the profile's.
pub const FILE_ENV: &str = "NV_GFX_FILE";
/// A preset for the run: wins over the file's.
pub const PRESET_ENV: &str = "NV_GFX_PRESET";
/// Values for the run (`ao.quality=high,shadows.enabled=true`): win over everything.
pub const VALUES_ENV: &str = "NV_GFX";

/// What was read at start.
#[derive(Debug)]
pub struct Read {
    /// The file read, if any.
    pub file: Option<(PathBuf, SettingsFile)>,
    pub override_preset: Option<String>,
    pub overrides: Option<SettingsFile>,
}

/// Reads the inputs: `profile_file` (the profile's file in a play run, else `None`) unless
/// `NV_GFX_FILE` names another, then `NV_GFX_PRESET` and `NV_GFX`. A file that is not there is no
/// file; one that cannot be read, a malformed `NV_GFX` or an unknown `NV_GFX_PRESET` stops the start
/// with a plain message, so a misspelt choice never runs a different picture.
pub fn read(
    env: impl Fn(&str) -> Option<String>,
    profile_file: Option<PathBuf>,
) -> Result<Read, String> {
    let named = env(FILE_ENV)
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let path = named.clone().or(profile_file);
    let file = match path {
        None => None,
        Some(p) => match std::fs::read(&p) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes).map_err(|_| {
                    format!("the graphics settings {} are not UTF-8 text", p.display())
                })?;
                Some((p, SettingsFile::parse(&text)))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && named.is_none() => None,
            Err(e) => {
                return Err(format!(
                    "can't read the graphics settings {}: {e}",
                    p.display()
                ))
            }
        },
    };
    let override_preset = env(PRESET_ENV)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    if let Some(p) = &override_preset {
        if builtin::presets().get(p).is_none() {
            let known: Vec<String> = builtin::presets()
                .list()
                .iter()
                .map(|p| p.id.clone())
                .collect();
            return Err(format!(
                "{PRESET_ENV}={p}: not a preset (known: {})",
                known.join(", ")
            ));
        }
    }
    let overrides = match env(VALUES_ENV).filter(|v| !v.trim().is_empty()) {
        None => None,
        Some(v) => {
            Some(SettingsFile::parse_overrides(&v).map_err(|why| format!("{VALUES_ENV}: {why}"))?)
        }
    };
    Ok(Read {
        file,
        override_preset,
        overrides,
    })
}

/// The settings at `place` from what was read.
pub fn resolve_at(read: &Read, place: &Place) -> Resolved {
    let specs = builtin::specs();
    let presets = builtin::presets();
    resolve(
        &Inputs {
            specs: &specs,
            presets: &presets,
            file: read.file.as_ref().map(|(_, f)| f),
            override_preset: read.override_preset.as_deref(),
            overrides: read.overrides.as_ref(),
        },
        place,
    )
}

/// What the start does with the settings beside the run's choice: the levels set in the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// `ao.quality` (set while the game runs too).
    pub ao_quality: d3d9_wgpu::scene_light::Quality,
    /// `shadows.quality`: the map size.
    pub shadow_map_size: u32,
    /// `light.ambient_exterior` and `light.ambient_interior` (set while the game runs too).
    pub ambient: AmbientShares,
    /// `textures.anisotropy` (set while the game runs too): the forced level, 0 for the game's.
    pub anisotropy: u32,
    /// `light.lamp_distance` (set while the game runs too): the scale of the lamps' fade distances.
    pub lamp_distance: f32,
    /// `light.land_lights` (set while the game runs too): extra passes for the lights past a land quad's first three.
    pub land_lights: bool,
    /// `light.far_lights` (set while the game runs too).
    pub far_lights: bool,
    /// `water.placed_reflections` (set while the game runs too).
    pub placed_reflections: engine::placed_reflections::Level,
    /// `textures.precise_targets` (set at the start only: the game makes its targets then).
    pub precise_targets: bool,
    /// `textures.precise_depth` (set at the start only: the game makes its depth surfaces then).
    pub precise_depth: bool,
    /// `textures.dither` (set at the start only: the game makes its back buffers then).
    pub dither: bool,
    /// The `post` module's picture steps at the present (set while the game runs too).
    pub present_fx: d3d9_wgpu::present_fx::Params,
    /// `display.vsync`: the present mode chosen, `None` for the game's (read when the swap chain is
    /// configured).
    pub vsync: Option<d3d9_wgpu::vsync::Vsync>,
    /// `shaders.loose` (set at the start only: the game makes its shaders then).
    pub loose_shaders: bool,
    /// `world.fog` (set while the game runs too): the scale of the fog distances.
    pub fog: f32,
    /// `post.smaa` (set while the game runs too).
    pub smaa: d3d9_wgpu::smaa::Quality,
    /// `post.tonemap` and `post.bloom` (set while the game runs too): the HDR seam's values.
    pub hdr: d3d9_wgpu::hdr_combine::Params,
    /// `shaders.reversed_depth` with `shaders.loose` (set at the start only: the renderer takes its depth
    /// clear value and bias as it is made). LOD Flicker Fix needs Shader Loader for its pack's shaders, so
    /// without loose shaders the range stays the game's.
    pub reversed_depth: bool,
}

/// Whether the settings ask for `shaders.reversed_depth` (taken only with `shaders.loose`).
fn reversed_depth_asked(r: &Resolved) -> bool {
    r.module("shaders")
        .expect("built in")
        .toggle("reversed_depth")
}

/// The light balance's shares as `f32` bits (the original's), read by the sky's sun light once a
/// frame ([`ambient_shares`]) and set at start and by the overlay ([`set_ambient_shares`]).
static AMBIENT: [AtomicU32; 9] = [
    AtomicU32::new(ONE_BITS),
    AtomicU32::new(ONE_BITS),
    AtomicU32::new(ONE_BITS),
    AtomicU32::new(ONE_BITS),
    AtomicU32::new(ONE_BITS),
    AtomicU32::new(0),
    AtomicU32::new(0),
    // 90 degrees: the moons' own path.
    AtomicU32::new(0x42b4_0000),
    AtomicU32::new(ONE_BITS),
];
/// The bits of 1.0, a share that leaves the game's value as it is.
const ONE_BITS: u32 = 0x3f80_0000;

/// The shares the sun light takes now (`engine::sky_sun::want_ambient_share`).
pub fn ambient_shares() -> AmbientShares {
    let at = |i: usize| f32::from_bits(AMBIENT[i].load(Ordering::Relaxed));
    AmbientShares {
        exterior: at(0),
        interior: at(1),
        night: at(2),
        sun: at(3),
        moon: at(4),
        dome: at(5),
        shade: at(6),
        moon_height: at(7),
        moon_specular: at(8),
    }
}

/// Sets the shares the sun light takes from the next frame on.
pub fn set_ambient_shares(s: AmbientShares) {
    for (slot, v) in AMBIENT.iter().zip([
        s.exterior,
        s.interior,
        s.night,
        s.sun,
        s.moon,
        s.dome,
        s.shade,
        s.moon_height,
        s.moon_specular,
    ]) {
        slot.store(v.to_bits(), Ordering::Relaxed);
    }
}

/// The sky light's colours, handed to the renderer's lookup.
pub fn sky_fill(f: engine::sky_sun::SkyFill) {
    d3d9_wgpu::sun_shadow::set_sky_fill(
        f.top,
        f.ground,
        f.dome,
        f.ambient_over_direct,
        f.shade,
        f.highlight,
    );
}

/// The run's choice with the modules' values over it, and the levels. A value whose source is the
/// original leaves the choice's field as the older keys set it.
pub fn apply(mut choice: Choice, r: &Resolved) -> (Choice, Levels) {
    let set = |m: &fork_gfx::ModuleSettings, key: &str| {
        let i = m
            .spec
            .settings
            .iter()
            .position(|s| s.key == key)
            .expect("a built-in key");
        m.sources[i] != Source::Original
    };
    let ao = r.module("ao").expect("built in");
    if set(ao, "enabled") {
        choice.ambient_occlusion = ao.toggle("enabled");
    }
    if set(ao, "strength") {
        choice.ambient_occlusion_strength =
            d3d9_wgpu::scene_light::clamp_strength(ao.slider("strength") as f32);
    }
    let sh = r.module("shadows").expect("built in");
    if set(sh, "enabled") {
        choice.sun_shadows = sh.toggle("enabled");
    }
    if set(sh, "characters") {
        choice.sun_shadow_characters = sh.toggle("characters");
    }
    if set(sh, "light_from_sky") {
        choice.sun_light_from_sky = sh.toggle("light_from_sky");
    }
    let display = r.module("display").expect("built in");
    if set(display, "frame_limit") {
        choice.frame_limit = display.slider("frame_limit").round().max(0.0) as u32;
    }
    let ao_quality =
        d3d9_wgpu::scene_light::Quality::parse(ao.choice("quality")).expect("the schema's options");
    let shadow_map_size = match sh.choice("quality") {
        "low" => d3d9_wgpu::sun_shadow::MAP_SIZES[0],
        "high" => d3d9_wgpu::sun_shadow::MAP_SIZES[2],
        _ => d3d9_wgpu::sun_shadow::MAP_SIZES[1],
    };
    let light = r.module("light").expect("built in");
    let ambient = AmbientShares {
        exterior: light.slider("ambient_exterior") as f32,
        interior: light.slider("ambient_interior") as f32,
        night: light.slider("ambient_night") as f32,
        sun: light.slider("sun") as f32,
        moon: light.slider("moon") as f32,
        dome: light.slider("sky_dome") as f32,
        shade: light.slider("shade_fill") as f32,
        moon_height: light.slider("moon_max_height") as f32,
        moon_specular: light.slider("moon_specular") as f32,
    };
    let anisotropy = r
        .module("textures")
        .expect("built in")
        .choice("anisotropy")
        .strip_prefix('x')
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    (
        choice,
        Levels {
            ao_quality,
            shadow_map_size,
            ambient,
            anisotropy,
            lamp_distance: light.slider("lamp_distance") as f32,
            land_lights: light.toggle("land_lights"),
            far_lights: light.toggle("far_lights"),
            placed_reflections: placed_reflections(
                r.module("water")
                    .expect("built in")
                    .choice("placed_reflections"),
            ),
            precise_targets: r
                .module("textures")
                .expect("built in")
                .toggle("precise_targets"),
            precise_depth: r
                .module("textures")
                .expect("built in")
                .toggle("precise_depth"),
            dither: r.module("textures").expect("built in").toggle("dither"),
            loose_shaders: r.module("shaders").expect("built in").toggle("loose"),
            fog: r.module("world").expect("built in").slider("fog") as f32,
            smaa: d3d9_wgpu::smaa::Quality::parse(
                r.module("post").expect("built in").choice("smaa"),
            )
            .expect("the schema's options"),
            reversed_depth: reversed_depth_asked(r)
                && r.module("shaders").expect("built in").toggle("loose"),
            present_fx: present_fx(r.module("post").expect("built in")),
            hdr: hdr(r.module("post").expect("built in")),
            vsync: d3d9_wgpu::vsync::Vsync::parse(display.choice("vsync")),
        },
    )
}

/// The `post` module's values as the picture steps take them.
fn present_fx(m: &fork_gfx::ModuleSettings) -> d3d9_wgpu::present_fx::Params {
    d3d9_wgpu::present_fx::Params {
        sharpen: m.slider("sharpen") as f32,
        exposure: m.slider("exposure") as f32,
        warmth: m.slider("warmth") as f32,
        saturation: m.slider("saturation") as f32,
        contrast: m.slider("contrast") as f32,
        vignette: m.slider("vignette") as f32,
        grain: m.slider("grain") as f32,
        chromatic: m.slider("chromatic") as f32,
    }
}

/// The `post` module's values as the HDR seam takes them (`d3d9_wgpu::hdr_combine`).
fn hdr(m: &fork_gfx::ModuleSettings) -> d3d9_wgpu::hdr_combine::Params {
    d3d9_wgpu::hdr_combine::Params {
        curve: d3d9_wgpu::hdr_combine::Curve::parse(m.choice("tonemap")),
        bloom: m.slider("bloom") as f32,
    }
}

/// `water.placed_reflections`' choice as the engine's level.
fn placed_reflections(choice: &str) -> engine::placed_reflections::Level {
    use engine::placed_reflections::Level;
    match choice {
        "low" => Level::Low,
        "high" => Level::High,
        _ => Level::Game,
    }
}

/// The profile's settings file: beside the run's `Fallout.ini`.
pub fn profile_file(game_ini: &Path) -> Option<PathBuf> {
    game_ini.parent().map(|d| d.join(fork_gfx::FILE_NAME))
}

/// At start: reads and resolves the settings (the place is not known yet: the global layer and the
/// presets' global layer), applies them to `choice` and sets the renderer's levels. Returns the new
/// choice and the lines to log.
pub fn start(
    choice: &Choice,
    env: impl Fn(&str) -> Option<String>,
) -> Result<(Choice, Vec<String>), String> {
    let profile = crate::fixes::is_play_run(&env)
        .then(crate::game_ini::path)
        .flatten()
        .and_then(|ini| profile_file(&ini));
    let read = read(&env, profile.clone())?;
    let r = resolve_at(&read, &Place::default());
    let mut lines = Vec::new();
    if let Some((path, file)) = &read.file {
        lines.push(format!(
            "nv-rs: graphics settings from {} (preset {})",
            path.display(),
            r.preset
        ));
        lines.extend(
            file.notes
                .iter()
                .map(|n| format!("nv-rs: graphics settings {}: {n}", path.display())),
        );
    } else if read.override_preset.is_some() || read.overrides.is_some() {
        lines.push(format!(
            "nv-rs: graphics settings from {PRESET_ENV} / {VALUES_ENV} (preset {})",
            r.preset
        ));
    }
    lines.extend(
        r.notes
            .iter()
            .map(|n| format!("nv-rs: graphics settings: {n}")),
    );
    let started = choice.clone();
    let (choice, levels) = apply(choice.clone(), &r);
    // The overlay (F10) edits the same settings while the game runs and writes them to the file
    // read (or, in a play run without one, the profile's).
    let path = read.file.as_ref().map(|(p, _)| p.clone()).or(profile);
    d3d9_wgpu::gfx_overlay::install(Some(session(read, path, started)));
    d3d9_wgpu::scene_light::set_quality(levels.ao_quality);
    d3d9_wgpu::sun_shadow::set_map_size(levels.shadow_map_size)?;
    set_ambient_shares(levels.ambient);
    d3d9_wgpu::state::forced_anisotropy::set(levels.anisotropy);
    engine::lamp_distance::set(levels.lamp_distance);
    engine::land_lights::set(levels.land_lights);
    engine::far_lights::set(levels.far_lights);
    engine::placed_reflections::set(levels.placed_reflections);
    engine::fog_distance::set(levels.fog);
    d3d9_wgpu::smaa::set(levels.smaa);
    d3d9_wgpu::hdr_combine::set(levels.hdr);
    d3d9_wgpu::format::precise_targets::set(levels.precise_targets);
    d3d9_wgpu::format::precise_depth::set(levels.precise_depth);
    d3d9_wgpu::format::dither::set(levels.dither);
    engine::loose_shaders::set(levels.loose_shaders);
    engine::reversed_depth::set(levels.reversed_depth);
    d3d9_wgpu::scene_light::reversed_depth::set(levels.reversed_depth);
    if reversed_depth_asked(&r) && !levels.reversed_depth {
        lines.push(
            "nv-rs: graphics: shaders.reversed_depth needs shaders.loose (LOD Flicker Fix's shaders); the depth range stays the game's"
                .to_string(),
        );
    }
    d3d9_wgpu::present_fx::set(levels.present_fx);
    d3d9_wgpu::vsync::set(levels.vsync);
    if !r.is_original() {
        lines.push(format!(
            "nv-rs: graphics: ambient occlusion {} ({:?}, strength {}), sun shadows {} (maps {}), fill light outdoors {} indoors {}",
            if choice.ambient_occlusion {
                "on"
            } else {
                "off"
            },
            levels.ao_quality,
            choice.ambient_occlusion_strength,
            if choice.sun_shadows { "on" } else { "off" },
            levels.shadow_map_size,
            levels.ambient.exterior,
            levels.ambient.interior
        ));
    }
    Ok((choice, lines))
}

/// The overlay's session: the settings as read, the file a change is written to, and the live
/// levels set again from the run's start-up `choice` with the new values over it.
pub fn session(
    read: Read,
    path: Option<PathBuf>,
    choice: Choice,
) -> d3d9_wgpu::gfx_overlay::Session {
    let mut live = fork_gfx::Live::new(builtin::specs(), builtin::presets());
    live.set_file(read.file.map(|(_, f)| f));
    live.set_overrides(read.override_preset, read.overrides);
    // The parts as the settings resolve at the start (what the run started with).
    let first = live
        .update(&Place::default())
        .map_or_else(|| choice.clone(), |r| apply(choice.clone(), r).0);
    let mut last_parts = d3d9_wgpu::scene_light::Parts {
        ambient_occlusion: first.ambient_occlusion,
        sun_shadows: first.sun_shadows,
    };
    d3d9_wgpu::gfx_overlay::Session::new(
        live,
        path,
        Box::new(move |r: &Resolved| {
            let (c, l) = apply(choice.clone(), r);
            // The panel's switches of the new lighting's parts turn them while the game runs (where
            // wgpu draws; Shift+F11 turns the same switch): only when the panel's values for them
            // changed, so another setting does not undo a Shift+F11.
            let parts = d3d9_wgpu::scene_light::Parts {
                ambient_occlusion: c.ambient_occlusion,
                sun_shadows: c.sun_shadows,
            };
            if parts != last_parts {
                last_parts = parts;
                d3d9_wgpu::scene_light::set_wanted(parts);
            }
            d3d9_wgpu::scene_light::set_quality(l.ao_quality);
            d3d9_wgpu::scene_light::set_live_strength(Some(c.ambient_occlusion_strength));
            set_ambient_shares(l.ambient);
            d3d9_wgpu::state::forced_anisotropy::set(l.anisotropy);
            engine::lamp_distance::set(l.lamp_distance);
            engine::land_lights::set(l.land_lights);
            engine::far_lights::set(l.far_lights);
            engine::placed_reflections::set(l.placed_reflections);
            engine::fog_distance::set(l.fog);
            d3d9_wgpu::smaa::set(l.smaa);
            d3d9_wgpu::hdr_combine::set(l.hdr);
            d3d9_wgpu::present_fx::set(l.present_fx);
            // The frame limit applies from the next frame; the present mode at the swap chain's
            // next configuration.
            crate::uncap::set_frame_limit(c.frame_limit);
            d3d9_wgpu::vsync::set(l.vsync);
        }),
    )
}

/// `PlayerCharacter` (the pointer) and its parent cell at `+0x40` (`008d6f30`), as
/// [`crate::report_place`] reads them.
const PLAYER: u32 = 0x011d_ea3c;
const PARENT_CELL: u32 = 0x40;

/// When the host finds out where the player is, for the layers by place (`worldspace`, `interior`,
/// `cell` in the settings file): once after each change of the player's cell, and only while the
/// place can matter (the overlay is open, or a layer by place exists). Otherwise a frame reads two
/// words of the game's memory and nothing else: no game code runs, so a run without such layers is
/// the run it was before.
#[derive(Debug, Default)]
pub struct PlaceWatch {
    /// The player's cell last seen (0: none).
    cell: u32,
    /// Whether the place of `cell` was handed on.
    told: bool,
}

impl PlaceWatch {
    pub const fn new() -> PlaceWatch {
        PlaceWatch {
            cell: 0,
            told: false,
        }
    }

    /// One frame with the player in `cell` (0: no player or no cell yet): the place from `read`
    /// when it is to be handed on, else `None`. `wanted` says whether the place matters now; it is
    /// asked only while the place of this cell was not handed on.
    pub fn step(
        &mut self,
        cell: u32,
        wanted: impl FnOnce() -> bool,
        read: impl FnOnce() -> Option<Place>,
    ) -> Option<Place> {
        if cell != self.cell {
            self.cell = cell;
            self.told = false;
        }
        if self.told || cell == 0 || !wanted() {
            return None;
        }
        self.told = true;
        read()
    }
}

/// The settings' place of a place read from the game: an interior names its cell only; outdoors the
/// world space and the cell. A form without an editor id is named by its form id.
pub fn place_of(p: &crate::report_place::Place) -> Place {
    let name = |n: &crate::report_place::Named| fork_gfx::PlaceName {
        editor_id: (!n.editor_id.is_empty()).then(|| n.editor_id.clone()),
        form_id: Some(n.form_id),
    };
    Place {
        worldspace: p.world_space.as_ref().map(name),
        interior: p.interior,
        cell: p.cell.as_ref().map(name),
    }
}

static PLACE_WATCH: std::sync::Mutex<PlaceWatch> = std::sync::Mutex::new(PlaceWatch::new());

/// Between two of the game's frames: the graphics settings follow the player's place. When the
/// cell changed and the place matters ([`PlaceWatch`]), the place is read and handed to the
/// overlay's session, which hands the values resolved there on for the next frame when they
/// changed (`d3d9_wgpu::gfx_overlay::set_place`).
pub fn note_place(e: &mut engine::Engine) {
    let player = e.mem.u32(PLAYER);
    let cell = if player == 0 {
        0
    } else {
        e.mem.u32(player.wrapping_add(PARENT_CELL))
    };
    let Ok(mut watch) = PLACE_WATCH.lock() else {
        return;
    };
    let Some(place) = watch.step(cell, d3d9_wgpu::gfx_overlay::wants_place, || {
        crate::report_place::read(e).map(|p| place_of(&p))
    }) else {
        return;
    };
    drop(watch);
    let named = |n: &Option<fork_gfx::PlaceName>| {
        n.as_ref().map_or_else(
            || "none".to_string(),
            |n| match (&n.editor_id, n.form_id) {
                (Some(e), _) => e.clone(),
                (None, Some(id)) => format!("{id:08X}"),
                (None, None) => "none".to_string(),
            },
        )
    };
    let text = if place.interior {
        format!("interior {}", named(&place.cell))
    } else {
        format!("{} cell {}", named(&place.worldspace), named(&place.cell))
    };
    if d3d9_wgpu::gfx_overlay::set_place(place) {
        fork_log::info!(target: "host", "nv-rs: graphics settings follow the place: {text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d3d9_wgpu::scene_light::Quality;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        }
    }

    fn levels(ao: Quality, size: u32) -> Levels {
        Levels {
            ao_quality: ao,
            shadow_map_size: size,
            ambient: AmbientShares::ORIGINAL,
            anisotropy: 0,
            lamp_distance: 1.0,
            land_lights: false,
            far_lights: false,
            placed_reflections: engine::placed_reflections::Level::Game,
            precise_targets: false,
            precise_depth: false,
            dither: false,
            loose_shaders: false,
            fog: 1.0,
            smaa: d3d9_wgpu::smaa::Quality::Off,
            hdr: d3d9_wgpu::hdr_combine::Params::ORIGINAL,
            reversed_depth: false,
            present_fx: d3d9_wgpu::present_fx::Params::ORIGINAL,
            vsync: None,
        }
    }

    #[test]
    fn nothing_chosen_changes_nothing() {
        let before = Choice::vanilla();
        let read = read(env(&[]), None).unwrap();
        let r = resolve_at(&read, &Place::default());
        assert!(r.is_original());
        let (after, l) = apply(before.clone(), &r);
        assert_eq!(after, before);
        assert_eq!(l, levels(Quality::Medium, 2048));
    }

    #[test]
    fn the_older_keys_still_decide_when_the_modules_say_nothing() {
        let mut before = Choice::vanilla();
        before.ambient_occlusion = true;
        before.ambient_occlusion_strength = 0.9;
        before.sun_shadows = true;
        let r = resolve_at(&read(env(&[]), None).unwrap(), &Place::default());
        let (after, _) = apply(before.clone(), &r);
        assert_eq!(after, before);
        // A value set in the settings wins over them.
        let r = resolve_at(
            &read(env(&[("NV_GFX", "ao.enabled=false")]), None).unwrap(),
            &Place::default(),
        );
        let (after, _) = apply(before, &r);
        assert!(!after.ambient_occlusion && after.sun_shadows);
    }

    #[test]
    fn a_preset_turns_its_modules_on_with_their_levels() {
        let r = resolve_at(
            &read(env(&[("NV_GFX_PRESET", "modern")]), None).unwrap(),
            &Place::default(),
        );
        let (c, l) = apply(Choice::vanilla(), &r);
        assert!(c.ambient_occlusion && c.sun_shadows);
        assert_eq!(c.ambient_occlusion_strength, 0.7);
        assert_eq!((l.ao_quality, l.shadow_map_size), (Quality::Medium, 2048));
        // Modern takes less of the game's fill light outdoors than indoors (nv-rs#768, #772).
        assert!(l.ambient.exterior < l.ambient.interior && l.ambient.interior <= 1.0);
        let r = resolve_at(
            &read(
                env(&[
                    ("NV_GFX_PRESET", "performance"),
                    (
                        "NV_GFX",
                        "shadows.enabled=true,shadows.quality=high,ao.strength=0.4",
                    ),
                ]),
                None,
            )
            .unwrap(),
            &Place::default(),
        );
        let (c, l) = apply(Choice::vanilla(), &r);
        assert!(c.ambient_occlusion && c.sun_shadows);
        assert!((c.ambient_occlusion_strength - 0.4).abs() < 1e-6);
        assert_eq!(l, levels(Quality::Low, 4096));
    }

    #[test]
    fn a_misspelt_choice_stops_the_start() {
        assert!(read(env(&[("NV_GFX_PRESET", "moden")]), None)
            .unwrap_err()
            .contains("not a preset"));
        assert!(read(env(&[("NV_GFX", "ao")]), None)
            .unwrap_err()
            .starts_with("NV_GFX:"));
        let missing = std::env::temp_dir().join("nv-rs-gfx-test-missing-file.toml");
        assert!(
            read(env(&[("NV_GFX_FILE", missing.to_str().unwrap())]), None).is_err(),
            "a named file must exist"
        );
        // The profile's file may be missing: no file.
        assert!(read(env(&[]), Some(missing)).unwrap().file.is_none());
    }

    #[test]
    fn the_profile_file_is_read_and_the_environment_wins_over_it() {
        let dir = std::env::temp_dir().join(format!("nv-rs-gfx-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("Fallout.ini");
        let file = profile_file(&ini).unwrap();
        assert_eq!(file, dir.join("nv-rs-graphics.toml"));
        std::fs::write(&file, "preset = \"modern\"\n[global.ao]\nquality = \"high\"\n[global.shadows]\nenabled = false\n").unwrap();
        let r = resolve_at(
            &read(env(&[]), Some(file.clone())).unwrap(),
            &Place::default(),
        );
        let (c, l) = apply(Choice::vanilla(), &r);
        assert!(c.ambient_occlusion && !c.sun_shadows);
        assert_eq!(l.ao_quality, Quality::High);
        let r = resolve_at(
            &read(env(&[("NV_GFX_PRESET", "original")]), Some(file)).unwrap(),
            &Place::default(),
        );
        let (c, l) = apply(Choice::vanilla(), &r);
        assert!(
            !c.ambient_occlusion,
            "the run's preset wins over the file's"
        );
        assert_eq!(
            l.ao_quality,
            Quality::High,
            "the file's own value still counts"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_light_balance_reaches_the_sun_lights_shares() {
        // Nothing chosen: the original's shares, whole.
        let r = resolve_at(&read(env(&[]), None).unwrap(), &Place::default());
        assert_eq!(
            apply(Choice::vanilla(), &r).1.ambient,
            AmbientShares::ORIGINAL
        );
        let r = resolve_at(
            &read(
                env(&[(
                    "NV_GFX",
                    "light.ambient_exterior=0.35,light.ambient_interior=0.9",
                )]),
                None,
            )
            .unwrap(),
            &Place::default(),
        );
        assert!(!r.is_original());
        let (c, l) = apply(Choice::vanilla(), &r);
        assert_eq!(c, Choice::vanilla(), "the light balance owns no older key");
        assert_eq!(
            l.ambient,
            AmbientShares {
                exterior: 0.35,
                interior: 0.9,
                ..AmbientShares::ORIGINAL
            }
        );
    }

    #[test]
    fn the_anisotropy_choice_reaches_the_samplers_level() {
        let level = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.anisotropy
        };
        assert_eq!(level(&[]), 0, "the game's by default");
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=x16")]), 16);
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=x4")]), 4);
        assert_eq!(level(&[("NV_GFX", "textures.anisotropy=game")]), 0);
        assert_eq!(level(&[("NV_GFX_PRESET", "original")]), 0);
        assert_eq!(level(&[("NV_GFX_PRESET", "modern")]), 16);
    }

    #[test]
    fn the_lamp_distance_is_the_game_s_unless_chosen() {
        let distance = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.lamp_distance
        };
        assert_eq!(distance(&[]), 1.0, "the game's fade by default");
        assert_eq!(distance(&[("NV_GFX_PRESET", "original")]), 1.0);
        assert_eq!(distance(&[("NV_GFX_PRESET", "modern")]), 16.0);
        assert_eq!(distance(&[("NV_GFX", "light.lamp_distance=8")]), 8.0);
    }

    #[test]
    fn land_lights_are_on_in_modern_and_off_otherwise_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.land_lights
        };
        assert!(!on(&[]), "the game's three lights by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(!on(&[("NV_GFX_PRESET", "performance")]));
        assert!(on(&[("NV_GFX_PRESET", "modern")]));
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "light.land_lights=false")
        ]));
        assert!(on(&[("NV_GFX", "light.land_lights=true")]));
    }

    #[test]
    fn far_lights_are_on_in_modern_and_off_otherwise_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.far_lights
        };
        assert!(!on(&[]), "the game's far view by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(
            on(&[("NV_GFX_PRESET", "modern")]),
            "modern shows the light points by night"
        );
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "light.far_lights=false")
        ]));
        assert!(!on(&[("NV_GFX_PRESET", "performance")]));
        assert!(on(&[("NV_GFX", "light.far_lights=true")]));
    }

    #[test]
    fn placed_water_reflects_the_sky_only_unless_chosen() {
        use engine::placed_reflections::Level;
        let level = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.placed_reflections
        };
        assert_eq!(
            level(&[]),
            Level::Game,
            "the game's sky reflection by default"
        );
        assert_eq!(level(&[("NV_GFX_PRESET", "original")]), Level::Game);
        assert_eq!(level(&[("NV_GFX_PRESET", "modern")]), Level::High);
        assert_eq!(
            level(&[("NV_GFX", "water.placed_reflections=low")]),
            Level::Low
        );
    }

    #[test]
    fn precise_targets_are_off_unless_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.precise_targets
        };
        assert!(!on(&[]), "the game's formats by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(on(&[("NV_GFX", "textures.precise_targets=true")]));
    }

    #[test]
    fn depth_is_made_float_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.precise_depth
        };
        assert!(!on(&[]), "the game's depth formats by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(on(&[("NV_GFX", "textures.precise_depth=true")]));
    }

    #[test]
    fn loose_shaders_are_looked_for_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.loose_shaders
        };
        assert!(!on(&[]), "the shader package's shaders by default");
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(on(&[("NV_GFX", "shaders.loose=true")]));
    }

    /// nv-rs#533: the depth range is reversed only when chosen, and only with loose shaders (LOD Flicker
    /// Fix's pack needs Shader Loader).
    #[test]
    fn the_depth_is_reversed_only_when_chosen_with_loose_shaders() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.reversed_depth
        };
        assert!(!on(&[]), "the game's range by default");
        assert!(!on(&[("NV_GFX_PRESET", "modern")]));
        assert!(
            !on(&[("NV_GFX", "shaders.reversed_depth=true")]),
            "not without loose shaders"
        );
        assert!(on(&[(
            "NV_GFX",
            "shaders.loose=true,shaders.reversed_depth=true"
        )]));
    }

    #[test]
    fn smaa_is_drawn_only_when_chosen() {
        use d3d9_wgpu::smaa::Quality;
        let smaa = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.smaa
        };
        assert_eq!(smaa(&[]), Quality::Off, "the game's frame by default");
        assert_eq!(smaa(&[("NV_GFX_PRESET", "modern")]), Quality::Off);
        assert_eq!(smaa(&[("NV_GFX", "post.smaa=ultra")]), Quality::Ultra);
        assert_eq!(smaa(&[("NV_GFX", "post.smaa=low")]), Quality::Low);
    }

    #[test]
    fn the_tone_curve_is_the_game_s_unless_chosen() {
        use d3d9_wgpu::hdr_combine::Curve;
        let curve = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.hdr.curve
        };
        assert_eq!(curve(&[]), Curve::Original, "the game's pass by default");
        assert_eq!(curve(&[("NV_GFX_PRESET", "modern")]), Curve::Original);
        assert_eq!(curve(&[("NV_GFX_PRESET", "performance")]), Curve::Original);
        assert_eq!(
            curve(&[("NV_GFX", "post.tonemap=neutral")]),
            Curve::PbrNeutral
        );
        assert_eq!(curve(&[("NV_GFX", "post.tonemap=aces")]), Curve::Aces);
        assert_eq!(
            curve(&[("NV_GFX", "post.tonemap=reinhard")]),
            Curve::Reinhard
        );
    }

    #[test]
    fn the_bloom_is_the_game_s_unless_chosen() {
        let bloom = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.hdr
        };
        assert!(bloom(&[]).is_original(), "the game's pass by default");
        assert!(bloom(&[("NV_GFX_PRESET", "modern")]).is_original());
        assert_eq!(bloom(&[("NV_GFX", "post.bloom=0")]).bloom, 0.0);
        let both = bloom(&[("NV_GFX", "post.bloom=2,post.tonemap=aces")]);
        assert_eq!(both.bloom, 2.0);
        assert_eq!(both.curve, d3d9_wgpu::hdr_combine::Curve::Aces);
    }

    #[test]
    fn the_fog_is_the_game_s_unless_chosen() {
        let fog = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.fog
        };
        assert_eq!(fog(&[]), 1.0, "the game's fog distances by default");
        assert_eq!(fog(&[("NV_GFX_PRESET", "modern")]), 1.0);
        assert_eq!(fog(&[("NV_GFX_PRESET", "performance")]), 1.0);
        assert_eq!(fog(&[("NV_GFX", "world.fog=3")]), 3.0);
    }

    #[test]
    fn the_last_step_is_dithered_only_when_chosen() {
        let on = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.dither
        };
        assert!(!on(&[]), "the game's 8-bit back buffers by default");
        assert!(!on(&[("NV_GFX_PRESET", "original")]));
        assert!(
            on(&[("NV_GFX_PRESET", "modern")]),
            "modern shows the dithered frame"
        );
        assert!(!on(&[
            ("NV_GFX_PRESET", "modern"),
            ("NV_GFX", "textures.dither=false")
        ]));
        assert!(on(&[("NV_GFX", "textures.dither=true")]));
    }

    #[test]
    fn sharpening_reaches_the_picture_steps_only_when_chosen() {
        let sharpen = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.present_fx
        };
        assert!(sharpen(&[]).is_original(), "the game's frame by default");
        assert!(sharpen(&[("NV_GFX_PRESET", "modern")]).is_original());
        assert_eq!(
            sharpen(&[("NV_GFX", "post.sharpen=0.35")]).sharpen,
            0.35,
            "post.sharpen"
        );
    }

    #[test]
    fn the_colour_grade_reaches_the_picture_steps_only_when_chosen() {
        let fx = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.present_fx
        };
        assert!(!fx(&[]).grades(), "the game's colours by default");
        assert!(!fx(&[("NV_GFX_PRESET", "modern")]).grades());
        let p = fx(&[(
            "NV_GFX",
            "post.exposure=0.5,post.warmth=-0.25,post.saturation=1.25,post.contrast=0.75",
        )]);
        assert_eq!(
            (p.exposure, p.warmth, p.saturation, p.contrast),
            (0.5, -0.25, 1.25, 0.75)
        );
    }

    #[test]
    fn the_film_effects_reach_the_picture_steps_only_when_chosen() {
        let fx = |pairs: &[(&str, &str)]| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            apply(Choice::vanilla(), &r).1.present_fx
        };
        assert!(!fx(&[]).films(), "the game's picture by default");
        assert!(!fx(&[("NV_GFX_PRESET", "modern")]).films());
        let p = fx(&[("NV_GFX", "post.vignette=0.25,post.grain=0.5")]);
        assert_eq!((p.vignette, p.grain), (0.25, 0.5));
        assert!(!fx(&[]).films() && p.chromatic == 0.0);
        let p = fx(&[("NV_GFX", "post.chromatic=0.6")]);
        assert!(p.films());
        assert_eq!(p.chromatic, 0.6);
    }

    #[test]
    fn the_display_settings_replace_the_older_keys_only_when_set() {
        use d3d9_wgpu::vsync::Vsync;
        let at = |pairs: &[(&str, &str)], before: Choice| {
            let r = resolve_at(&read(env(pairs), None).unwrap(), &Place::default());
            let (c, l) = apply(before, &r);
            (c.frame_limit, l.vsync)
        };
        // Nothing set: the run's own limit (launcher, Fallout.ini, NV_FPS_LIMIT) and the game's mode.
        let mut limited = Choice::vanilla();
        limited.frame_limit = 60;
        assert_eq!(at(&[], limited.clone()), (60, None));
        assert_eq!(
            at(&[("NV_GFX_PRESET", "modern")], limited.clone()),
            (60, None)
        );
        // Set: it wins, 0 included (no limit).
        assert_eq!(
            at(&[("NV_GFX", "display.frame_limit=141")], limited.clone()),
            (141, None)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.frame_limit=0")], limited.clone()),
            (0, None)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=off")], limited.clone()),
            (60, Some(Vsync::Off))
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=on")], limited.clone()).1,
            Some(Vsync::On)
        );
        assert_eq!(
            at(&[("NV_GFX", "display.vsync=fast")], limited).1,
            Some(Vsync::Fast)
        );
    }

    #[test]
    fn every_built_in_module_is_applied() {
        // A module added to fork_gfx::builtin needs its switches here: this list is the check.
        let ids: Vec<&str> = builtin::specs().iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "ao", "shadows", "light", "water", "world", "textures", "post", "display",
                "shaders"
            ]
        );
    }

    /// The place is read once per cell, and only while it matters: with no layer by place and the
    /// overlay closed no game code runs at all; the first frame it matters in the same cell reads
    /// it; a new cell reads it again.
    #[test]
    fn the_place_is_read_once_per_cell_and_only_while_it_matters() {
        let mut w = PlaceWatch::new();
        let mut reads = 0;
        let mut step = |w: &mut PlaceWatch, cell: u32, wanted: bool| {
            w.step(
                cell,
                || wanted,
                || {
                    reads += 1;
                    Some(Place::default())
                },
            )
            .is_some()
        };
        assert!(!step(&mut w, 0, true), "no player yet");
        assert!(!step(&mut w, 0x10, false), "no layer by place");
        assert!(!step(&mut w, 0x10, false));
        assert!(step(&mut w, 0x10, true), "the overlay opened in that cell");
        assert!(!step(&mut w, 0x10, true), "told once");
        assert!(step(&mut w, 0x20, true), "a new cell");
        assert!(
            !step(&mut w, 0x30, false),
            "a new cell that does not matter"
        );
        assert!(!step(&mut w, 0, true), "the player gone (a load)");
        assert!(
            step(&mut w, 0x30, true),
            "back, the same cell as before the load"
        );
        assert_eq!(reads, 3);
    }

    /// The settings' place names forms by editor id where the game has one, and always by form id;
    /// an interior names no world space.
    #[test]
    fn a_place_read_from_the_game_names_its_layers() {
        use crate::report_place::{Named, Place as Read};
        let named = |e: &str, id: u32| Named {
            editor_id: e.into(),
            form_id: id,
        };
        let outside = Read {
            cell: Some(named("", 0x000d_e4c2)),
            interior: false,
            world_space: Some(named("WastelandNV", 0x000d_a726)),
            ..Read::default()
        };
        let p = place_of(&outside);
        assert!(!p.interior);
        assert!(fork_gfx::Layer::Worldspace("wastelandnv".into()).applies(&p));
        assert!(fork_gfx::Layer::Cell("000DE4C2".into()).applies(&p));
        assert!(!fork_gfx::Layer::Interior.applies(&p));
        let house = Read {
            cell: Some(named("GSDocMitchellHouse", 0x0010_4c7c)),
            interior: true,
            ..Read::default()
        };
        let p = place_of(&house);
        assert!(fork_gfx::Layer::Interior.applies(&p));
        assert!(fork_gfx::Layer::Cell("GSDocMitchellHouse".into()).applies(&p));
        assert!(fork_gfx::Layer::Cell("0x104c7c".into()).applies(&p));
        assert!(!fork_gfx::Layer::Worldspace("WastelandNV".into()).applies(&p));
    }

    #[test]
    fn every_pass_of_the_effect_chain_is_declared_by_a_graphics_module() {
        use d3d9_wgpu::pass_slots::Slot;
        let passes: Vec<(&str, fork_gfx::Insertion, &[fork_gfx::Input])> =
            fork_gfx::builtin::specs()
                .iter()
                .flat_map(|m| m.owns)
                .filter_map(|o| match o {
                    fork_gfx::Owns::Pass { name, at, reads } => Some((*name, *at, *reads)),
                    _ => None,
                })
                .collect();
        for s in d3d9_wgpu::effect_chain::BUILT_IN {
            let (_, at, reads) = passes
                .iter()
                .find(|(n, ..)| *n == s.name)
                .unwrap_or_else(|| panic!("{}: no module declares it", s.name));
            let slot = match at {
                fork_gfx::Insertion::AfterWorld => Slot::AfterWorld,
                fork_gfx::Insertion::BeforeInterface => Slot::BeforeInterface,
                fork_gfx::Insertion::AtPresent => Slot::AtPresent,
                fork_gfx::Insertion::InHdrStep => panic!(
                    "{}: the HDR seam replaces one of the game's draws and is no slot of the chain",
                    s.name
                ),
            };
            assert_eq!(slot, s.slot, "{}", s.name);
            let declared: Vec<&str> = reads.iter().map(|i| i.name()).collect();
            let read: Vec<&str> = s.reads.iter().map(|i| i.name()).collect();
            assert_eq!(declared, read, "{}", s.name);
        }
        // The HDR seam replaces one of the game's draws: declared, and no pass of the chain.
        let in_hdr: Vec<&str> = passes
            .iter()
            .filter(|(_, at, _)| *at == fork_gfx::Insertion::InHdrStep)
            .map(|(n, ..)| *n)
            .collect();
        assert_eq!(in_hdr, d3d9_wgpu::effect_chain::REPLACED);
        for n in d3d9_wgpu::effect_chain::REPLACED {
            assert!(
                d3d9_wgpu::effect_chain::BUILT_IN
                    .iter()
                    .all(|s| s.name != *n),
                "{n}: a replaced draw is not a pass of a slot"
            );
        }
    }
}
