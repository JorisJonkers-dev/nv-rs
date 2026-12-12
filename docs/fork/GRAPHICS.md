# Graphics settings

Fork-only. Design: [ADR-0019](adr/0019-graphics-modules.md); issues nv-rs#591 (graphics modules) and nv-rs#592 (this
slice). A fresh install draws the original picture exactly: every setting below starts at the value that draws the
original, and the `Original` preset is all of them.

## Where the settings are

One file per profile, `nv-rs-graphics.toml`, beside the profile's `Fallout.ini` (`My Games/FalloutNV` in the run's
Documents folder). A launcher's play run reads it; a scripted run reads it only when `NV_GFX_FILE` names it. raul's
Settings page edits the same file.

```toml
version = 1
preset = "modern"                  # original (the default), modern, performance

[global.ao]                        # every place
quality = "high"

[worldspace.WastelandNV.shadows]   # outdoors in one world space (editor id, or form id in hex)
quality = "low"

[interior.ao]                      # every interior cell
strength = 0.5

[cell.GSDocMitchellHouse.ao]       # one cell (editor id, or form id in hex)
enabled = false
```

A value is taken, weakest first, from: the original, the preset, the file's `global`, `worldspace`, `interior` and
`cell` tables, then `NV_GFX`. Keys the engine does not know, comments and lines it cannot read are kept when the file is
written; what it cannot use is named once in the log (`nv-rs: graphics settings ...`).

The world space, interior and cell layers follow the player while playing (`host::fork_graphics::note_place`): after
the player's cell changes, the settings are resolved at the new place and, when a value changed, applied from the next
frame, with one log line (`nv-rs: graphics settings follow the place: ...`). A cell is named by its editor id or its
form id in hex, so an exterior cell without an editor id (most of them) is named by form id. What follows the place:
every setting that applies live, and `ao.enabled` and `shadows.enabled`, which turn the parts as Shift+F11 does where the switch is allowed. The
settings that apply at the next start (`shadows.quality`, `characters`, `light_from_sky`, `textures.precise_targets`,
`dither`) take their global value: the game starts before it has a place. Cost: with no layer by place and the overlay
closed, a frame reads two words of the game's memory and no game code runs, so such a run is the run it was before;
otherwise the place is read once per cell change.

## Presets

| Preset | Ambient occlusion | Sun shadows | Light balance (fill light outdoors, indoors) |
| --- | --- | --- | --- |
| `original` | off | off | 1, 1 |
| `modern` | on, medium, strength 0.7 | on, medium (2048) | 0.7, 1, with light from the sky (see Light balance) |
| `performance` | on, low, strength 0.6 | off | 1, 1 |

`modern` also makes placed lakes and rivers mirror the land (`water.placed_reflections` `high`, see Water) and shows a far
view's lamp points by night (`light.far_lights`).

A preset is a settings file (`crates/fork-gfx/presets/`); a value set in the profile's file wins over it.

## The overlay in the game

F10 opens and closes it (Escape closes it too), while the engine draws the game with Vulkan. It lists the preset and
every module's settings, each with where its value comes from (`original`, `preset modern`, `global`, `interior`, ...)
and, for a setting that takes effect only at the next start, "next start" once it was changed.

- The keyboard works it: Tab and Shift+Tab move between the controls, Space and Enter switch or open one, the arrows
  move a slider or a list. While it is open, keys pressed go to the overlay and not to the game; keys let go still
  reach the game, so nothing you held when you opened it stays held. The mouse is not used yet.
- "Changes go to" chooses the layer a change is written to: everywhere (the default), outdoors in the current world
  space, every interior, or the current cell.
- A change applies in the next frame where the setting is live, and is written to the profile's `nv-rs-graphics.toml`
  at once (keys and comments the engine does not know are kept). A scripted run that reads no file applies the change
  and keeps nothing.
- The overlay is drawn after the frame is captured: it is never in an F12 report, a screenshot the engine takes or a
  scene picture. Closed, it costs nothing; open, about 0.15 ms of the processor's time and 0.03 ms of the card's at
  2560x1440. Its text is the frame-rate counter's font, twice as large from 1440 lines up.

## The modules

### Ambient occlusion (`ao`)

A soft shade in corners, creases and where things meet the ground; the port's GTAO step at half resolution
(`crates/d3d9-wgpu/src/scene_light.rs`). Not in the original game; Vulkan only.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `enabled` | true, false | false | at the next start |
| `quality` | `low` (1 slice of 4 steps a side), `medium` (2 x 4), `high` (3 x 6) | `medium` | live |
| `strength` | 0.1 to 1.0 | 0.7 | live |

### Sun shadows (`shadows`)

Objects cast shadows from the game's sun and moon light in four cascades out to about 140 m
(`crates/d3d9-wgpu/src/sun_shadow.rs`). Not in the original game; Vulkan only.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `enabled` | true, false | false | at the next start |
| `quality` | `low` (maps of 1024 pixels), `medium` (2048), `high` (4096) | `medium` | at the next start |
| `characters` | true, false: people, creatures and you in third person cast them too | true | at the next start |
| `light_from_sky` | true, false: the light comes from the sun disc and the moon | true | at the next start |

The older keys (`[nv-rs Display] bAmbientOcclusion`, `fAmbientOcclusionStrength`, `bSunShadows`,
`bSunShadowsCharacters`, `bSunLightFromSky` and their `NV_*` variables) still work; a value set in the graphics settings
wins over them.

### Light balance (`light`)

The game lifts every lit surface by a flat fill light: the weather's ambient colour outdoors, the cell's indoors. It
stands in for the light the sky and the ground bounce into shade. With the port's own shade (ambient occlusion, sun
shadows) and the light from the sky (the sun light comes from the disc, so ground at midday faces it squarely) the whole
fill on top washes the picture out: under `modern` with the whole fill, sunlit ground at the standard day views was 1.7
times as bright as under `original` on the plain game and 1.45 times on a 312-mod profile (nv-rs#768). The light balance
hands the lit shaders a share of that fill (`crates/engine-fallout-env/src/units/fallout_shared_sky/sun.rs`,
`AmbientShare`); the sky's own colours, the fog and water are unchanged. Far objects take the same share.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `ambient_exterior` | 0 (no fill: sun, moon and lamps only) to 1 | 1 | live |
| `ambient_interior` | 0 (no fill: the cell's directional light and lamps only) to 1 | 1 | live |
| `ambient_night` | the share of the fill at night, 0 to 1 | 1 | live |
| `sun` | the share of the sun's direct light by day, 0.3 to 1 | 1 | live |
| `moon` | the share of the moon's direct light at night, 0.3 to 1 | 1 | live |
| `moon_max_height` | how high the moon climbs, 15 to 90 degrees; the drawn moon and its light move together; 90 is the game's path | 90 | live |
| `moon_specular` | how strongly glossy materials catch the moon, 0 to 8; 1 is the game's highlight; needs `sky_dome` and the light from the sun and moon discs | 1 | live |
| `lamp_distance` | how far away lamps, street lights and lit signs still light their surroundings, as a multiple of the game's light fade distance (Options, light fade); every point light alike, shadows untouched | 1 | live |
| `sky_dome` | how much of the fill follows the sky, 0 (the game's flat light) to 1; needs sun shadows | 0 | live |
| `shade_fill` | how much more sky light reaches surfaces the sun or moon does not, 0 to 2; needs `sky_dome` | 0 | live |
| `land_lights` | `false`, `true`: a land quad's lights past the first three (up to nine more) are drawn in extra passes added to the picture; off, the game's three | `false` (`modern`: `true`) | live |
| `far_lights` | `false`, `true`: a far-view block's light-point shape (marked `FarLights`) drawn by night, faded over the sunset and sunrise; off, never drawn | `false` (`modern`: `true`) | live |

`lamp_distance` 16 under `modern` (nv-rs#911): measured at Primm by night (the Beautiful set, 142 plugins), the game
drops every point light past its fade distance (`ShadowSceneLight::TestFrustumCull`, `00b9e970`). With the game's default
light fade (start 1000 units, dropped at 1500) and the earlier `modern` value 4, the fade ran from 4,000 to 6,000 units: lamps
past 6,000 units were dropped, so only the nearest two or three lamps of a street lit its ground. At 16 the fade runs from
16,000 to 24,000 units. With 5x5 loaded cells (`uGridsToLoad` 5) the loaded area ends 14,500 units from the middle cell's
centre on the diagonal and at most about 17,400 units from the camera, so no lamp the game has loaded is dropped and only
lamps in the far corners are dimmed a little. With the light fade slider or `uGridsToLoad` raised the same scale reaches
further or falls short. A land quad (2048 units square) is drawn by the game with the sun and at most three point
lights (`AddLandscapePasses_2x`, `00bdf3e0`: the `LANDnO4` pass takes the first three active lights of the quad, in the list's
order); `light.land_lights` (on under `modern`, nv-rs#912) draws the lights past the third (up to nine more) in extra passes of
the same shader, three to a pass, added to the picture. The land pixel shader adds the ambient colour and fogs its result in every
pass, so for these passes the ambient, the sun's colour and the fog colour are set to zero: they add only their point lights.
One limit stays, the game's: a lamp in a cell that is not loaded has no light; only the far view's light points (`far_lights`) show it.
In the graphics atlas `land_lights` is the capability "More lights per surface" (`point-lights`) for the land only: every
other surface is lit as the game lights it.

Which light kinds get the longer reach (nv-rs#1040): all of them. The scale is applied in `ShadowSceneLight::TestFrustumCull`
to every light the culler sees, with no branch on the kind, so the fade distances of street lamps, lit signs and neon, campfires,
burning barrels and torches (flickering and pulsing placed lights), muzzle flashes, spell and effect lights, and the lights
that moving actors carry are all multiplied alike. What differs is what the far view can show once a light is outside the loaded
cells (`far_lights`, written by lodwright 0.21.0 and later, which gives a point to every placed light that stands when the game
starts and reaches at least 256 units, steady, flickering or pulsing alike; the point itself does not flicker):

| Light kind | Reach (`lamp_distance`) | Far point (`far_lights`) |
| --- | --- | --- |
| Steady placed lights: street lamps, signs, neon, lit windows | yes | yes |
| Flickering and pulsing placed lights: campfires, burning barrels, torches, lanterns | yes | yes (since lodwright 0.21.0) |
| Muzzle flashes, spell and effect lights | yes | no: not placed lights |
| Lights carried by moving actors | yes | no: they move |

The last two rows cannot be shot with the static scene tool, since nothing there fires or walks; the typed test
`lights_test_frustum_cull` and `lamp_distance_scales_the_fade_and_one_keeps_the_game_s` cover the culler for any light.

`far_lights` (`engine::far_lights`, `bgsdistantobjectblock.rs`): a far-object block file may hold, as a direct child of its
root node after the block mesh, a shape carrying an extra data object named `FarLights`: small unlit points where the
world's lamps stand, written by a far-view tool. The block's prepare leaves that shape out of the far-building treatment
(no alpha test, no far-building flags, no shader clone) and gives it the shader its own property names. Off, the shape is
hidden, so the far view is the game's. On, the sky's update works out a night factor from the climate's transition
hours (0 from the end of the sunrise to the start of the sunset, rising linearly to 1 over the sunset, 1 at night, falling
over the sunrise; steps of 1/64) and, when it changes, gives every loaded block's far-lights shapes that factor as their
shader property's alpha (`fAlpha`), hidden at 0. The format the shape is drawn with is the file's: an additive
`NiAlphaProperty` with source alpha (`SRC_ALPHA`, `ONE`, as the game's own glow effects) fades with that alpha.
`modern` turns it on: a far view without such shapes draws as before, and lodwright writes them with its request option
`objects.far_lights`.

With `sky_dome`, faces toward the sky take the sky's colour and faces toward the ground a warm bounce, in shadow too, and
ambient occlusion outdoors dims only this sky light, not the direct light. At night the moon's direct light follows the
game's phase, fade and height, so a new moon gives no direct light and no moon shadow; a dim, cool starlight by surface
direction is the fill.

`modern` takes `ambient_exterior` 0.7, `ambient_interior` 1, `ambient_night` 1, `sun` 0.65, `moon` 0.75,
`moon_max_height` 45, `moon_specular` 2, `lamp_distance` 16, `sky_dome` 1 and `shade_fill` 0.2. Over 30 views of a 312-mod profile at 2560x1440, against
`original`: sunlit light 0.83 and shade 0.91 over the 22 day exteriors; moonlit light 0.82 and shade 0.96 over the 7 night
views (measured with `lamp_distance` 4). 45 degrees is the lowest moon height tested that keeps the detail check below at the night Strip skyline.

The sky light costs the card under 0.1 ms a frame at 2560x1440 on a high-end AMD card (`modern` with and without
`sky_dome` and `shade_fill`, 11 standard views, two runs: +0.03 and +0.08 ms), less than the difference between runs.

The moon highlight scales the one place in each of the game's specular shaders where the highlight meets the light's
colour (`wgsl::specular_reads`; 284 of the game's 2716 lit pixel shaders have a highlight, each with one such place). It
uses the materials' own gloss, follows the moon's direction, and is made from the moon's light, so a new moon gives none.
Surfaces whose shaders have no specular term gain nothing. At 4 ground starts to look wet, at 8 it does. Its cost is
within the difference between runs (-0.01 and +0.04 ms of card time at 2560x1440 on a high-end AMD card).

Known limits: glow is not separated from the occlusion; surfaces turned away from the true sun or moon can be much darker
than under `original` (a rock wall at Hoover Dam by day has 0.26 of its shade light); a single night view can differ
between runs of one build.

The picture case: draw the standard day views (`docs/fork/scenes/mojave-far.toml`) with `--variant original --variant
modern --variant-env modern:NV_GFX_PRESET=modern` in one run, then

```
nv-rs-scene light OUT/original/pictures OUT/modern/pictures --within 5
```

prints, per view, the sunlit, shade and ground light of `modern` against `original` (linear light of the lower 45% of
the picture; sunlit its brightest 40%, shade its darkest 20%) and exits 1 when the mean sunlit ratio is more than 5% from 1.

With `--max-lost-detail POINTS` it also exits 1 when a view gains more than that many points of dark blocks that show no
detail in the lower 55% of the picture: darkness alone passes, lost shapes and texture do not. The limit for `modern` is 5.

### Textures (`textures`)

`anisotropy` (nv-rs#829, `d3d9_wgpu::state::forced_anisotropy`): the game asks for anisotropic filtering on its
mipmapped textures at the level of `iMaxAnisotropy` in `[Display]` of `FalloutPrefs.ini` (the game reads it from that
file only, not from `Fallout.ini`): 8 when the file does not set it and at the launcher's High, 15 at Ultra, and 1 at
Low and Medium, where ground, roads and walls blur at grazing angles. A level forces anisotropic filtering, at that
level or the game's own when it asks for more, on every sampler that filters a mipmapped texture linearly as it shrinks
it; point sampling, render targets read without mipmaps and depth stay as the game set them. It is what DXVK's
`d3d9.samplerAnisotropy` offers. Measured at 2560x1440 on four grazing views (pull request): x16 against the game's 8
changes under 0.1 % of the pixels; against the game's 1, 0.8 to 3.4 % (gratings, fences and far roof edges sharpen).

`precise_targets` (nv-rs#830, `d3d9_wgpu::format::precise`): the game draws its scene, its image-space passes and its
menus into 8-bit colour render targets (`A8R8G8B8`, `X8R8G8B8`) unless its own HDR is on. Each pass that reads one and
writes the next rounds to 1/255, so smooth gradients (the night sky, fog, dark rooms) show steps. With the setting on, such
targets are made with 16 bits per channel, normalised (`Rgba16Unorm`); the game still sees its own format, read-backs
(`GetRenderTargetData`, the shot paths) give its 8-bit bytes (rounded to the nearest step), and the back buffers stay
8-bit (`dither` below keeps them in 16 bits). Normalised rather than float on purpose: every write and blend is clamped to 0..1 as in the 8-bit target. A first
build with 16-bit float targets turned the daytime sky white with the game's HDR off, because the bloom path brightens
the scene and scales it down again later and an 8-bit target clamps in between. With the game's HDR on (its default) the
scene targets are already float and the setting changes little (under 0.2 % of the pixels at the views measured); it
matters with HDR off. Needs 16-bit normalised formats on the card (the setting is ignored, with a log line, without them).
Costs twice the video memory of those targets. Read when the game makes its targets, so it applies from the next start.

`precise_depth` (nv-rs#831, `d3d9_wgpu::format::deep`): the game makes its depth surfaces `D24S8` (and `D24X8`, and
`INTZ` where it reads depth). wgpu's `Depth24Plus` formats behind them are 32-bit float on some cards (most AMD cards,
Apple) and true 24-bit on others, so far land, roads and LOD seams can z-fight differently by card. With the setting on,
those formats are made `Depth32Float` and `Depth32FloatStencil8` on every card, as DXVK's `d3d9.useD32forD24` does; the
game still sees its own format. The depth bias keeps the scale the layer uses for 32-bit float depth (2^23 steps per
unit, as DXVK does). This is the depth precision part of the plan's far-view behaviour (atlas `far-behave`); the reversed
depth of LOD Flicker Fix (nv-rs#533) is not built. Needs 32-bit float depth with stencil on the card (ignored, with a log
line, without it). Costs the depth surfaces' extra bytes (up to twice) where the card had true 24-bit depth; nothing
where it was float already. Applies from the next start.

`dither` (nv-rs#830, `d3d9_wgpu::dither`): the bands that stay with `precise_targets` come from the last step, where the
game's final pass (its HDR tone map, or the image-space passes) writes the frame into the 8-bit back buffer. With the
setting on, the back buffers are kept in 16 bits per channel too (the game still sees its own format), and at `Present` one
pass turns that frame into the 8-bit one shown: each channel becomes `floor((v * 255 + offset) / 65535)`, with an offset
in `0..65535` that is a fixed scramble of the pixel's place. A value between two 8-bit steps then shows as a fine grain of
the two neighbouring steps whose average is the true value, instead of one hard band; a value already on an 8-bit step
(menus, the HUD, flat colours) is shown exactly as before, at every pixel. The offsets depend only on the pixel, never on
the frame, so pictures repeat run to run and a still view does not shimmer. The window's frame, `NV_SHOT` captures and the
scene tool's pictures take the dithered frame; `GetRenderTargetData` of the back buffer gives the game its 8-bit bytes
rounded to the nearest step, as with `precise_targets`. Needs 16-bit normalised formats (ignored, with a log line, without
them). Costs one full-screen pass per frame and twice the back buffer's video memory. Applies from the next start.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `anisotropy` | `game` (the game's sampler states), `x2`, `x4`, `x8`, `x16` | `game` (`modern`: `x16`) | live |
| `precise_targets` | `false`, `true` | `false` (`modern`: `false`) | next start |
| `precise_depth` | `false`, `true` | `false` (`modern`: `false`) | next start |
| `dither` | `false`, `true` | `false` (`modern`: `true`) | next start |
### Water (`water`)

The game gives outdoor water two reflections: water at the world space's own water height (the `DNAM` default, -2300
in the Mojave) takes the world reflection (the sky and the far land, mirrored about that height); every other water placed
outdoors at a height of its own (Lake Mead and the Colorado at 2600, the lakes and rivers of most worlds) takes the sky
reflection only, so it mirrors the clouds and none of the land. That is the exe's choice (`004e21b0`), not a fault of the
port. The game also keeps a reflection of its own for each water group, made about the group's own plane with the sky,
the far land and objects, the near land and the references its water form names, but draws it only indoors.

| Setting | What it does | Default | Applies |
| --- | --- | --- | --- |
| `placed_reflections` | `game`: the original (sky only); `low`: outdoor groups away from the world's water height draw the game's own group reflection at low detail (sky, far land and far objects); `high`: every outdoor group, also at the world's water height, draws its own reflection holding the whole loaded scene (the game's world scene graph, as its world reflection holds it with `bForceHighDetailReflections`): land, statics, trees and buildings around the water, drawn in their colours (not as the sky-coloured silhouettes `bAutoWaterSilhouetteReflections` gives) | `game` | live |

With `low` or `high` the far (LOD) water takes the reflection of the highest such group below the viewer: its blocks
hold every lake and river of the world in one shape, so it cannot be split by height; the near water is the one the
viewer looks at. Far water at another height (a river below a lake) mirrors about the near water's plane then, as it
mirrored about the world's water height before. `modern` takes `high`.

Why `high` takes the whole scene (nv-rs#848): the game's group reflection holds the land and the references the water
references name as reflected, never the loaded statics around the water, so a river below a dam or a pool in a
courtyard built from statics mirrored nothing but the sky and the land. Water at the world's water height (the Colorado
below Hoover Dam at the Mojave's -2300, the Potomac at the Capital's 10500) took the world reflection map, which outdoors
holds only the sky and the far land. With `high` such groups take their own reflection too; `low` keeps the world map for
them. A water type that is nearly opaque (a short fog distance) shows little of any reflection: that is the data.

Cost: one more scene pass into a reflection target while placed water is in range (the pass the game draws indoors). At
Lake Mead on the plain game (`nv-rs-scene bench`, 1280x720 offscreen, five passes of 400 frames) two runs each of `game`
and `high` gave 203 and 139 against 230 and 191 average fps: the spread between runs of one setting is larger than any
difference, so the cost is not resolved by that bench.

### World (`world`)

Values of the world the game works out each frame, scaled; no pass is added.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `fog` | how far off the fog lies, 0.25 to 8 times the game's distances | 1 (every preset) | live |

`fog` (nv-rs#544, atlas `fog`; Simple Fog Remover's role in the NVR stack): each frame the sky works out the fog's near and
far distances (`Sky` at `0063bce0`: the hour's mix of the weather's fog table outdoors, the cell's fog indoors, else the
default) and pulls the far distance to the camera's far plane; the atmosphere hands them to the shaders' fog property.
The setting multiplies both final distances (`engine::fog_distance`, the port-added last step of that function), so a
surface at a distance `d` gets the fog the game gives at `d / fog`: at 2 far hills keep their colour twice as far, below 1
the fog comes closer. The fog's colour and power are the game's. Under water the water volume's fog is kept (that branch
returns before the scale). At 1 nothing is written: the distances are the exe's, bit for bit. Every renderer: the
distances are the game's own values, not a pass. Tests: `the_fog_scale_moves_the_fog_off_and_one_keeps_the_game_s` (the
scale's maths, its range, and the weather's distances scaled through `0063bce0`),
`the_fog_scale_leaves_the_water_fog_and_scales_after_the_far_plane`, `the_fog_is_the_game_s_unless_chosen` (fork-gfx and
host). Not seen in the game yet (the pull request says why); cost: two multiplies a frame.

### Picture (`post`)

Steps on the finished frame (`crates/d3d9-wgpu/src/present_fx.rs`), before the dithered last step
(`textures.dither`) and before the port's own overlays (F10, F11). Not in the original game. With every value at 0 the
step is left out and the frame is the game's, byte for byte; nothing is drawn. They run in the pass slot before the
interface (see "Pass slots" below): after the game's image space and before its HUD and menus, written back into the back
buffer the interface is then drawn into. A frame that does not reach that slot with the back buffer bound (a loading
screen; any frame, if the game's image space ends in another target) runs them at the present instead, over its HUD. What the game reads back of its back buffer after the slot holds the steps; the window, `NV_SHOT` and the scene tool's
pictures take the stepped one. Every wgpu backend (Vulkan, Direct3D 12, Metal).

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `sharpen` | 0 to 1 | 0 (every preset) | live |
| `exposure` | -2 to 2 stops | 0 (every preset) | live |
| `warmth` | -1 (cooler) to 1 (warmer) | 0 (every preset) | live |
| `saturation` | 0 (grey) to 2 | 1 (every preset) | live |
| `contrast` | 0.5 to 1.5 | 1 (every preset) | live |
| `vignette` | 0 to 1 | 0 (every preset) | live |
| `grain` | 0 to 1 | 0 (every preset) | live |
| `chromatic` | 0 to 1 | 0 (every preset) | live |
| `smaa` | `off`, `low`, `medium`, `high`, `ultra` | `off` (every preset) | live |
| `tonemap` | `game`, `neutral`, `aces`, `reinhard` | `game` (every preset) | live |
| `bloom` | 0 to 3 | 1 (every preset) | live |

`sharpen` (nv-rs#643): contrast-adaptive sharpening adapted from AMD FidelityFX CAS 1.0 (`ffx_cas.h`, the path without
scaling; MIT, AMD's notice in the source file). Per colour channel, the pixel is pushed away from its four direct
neighbours, `(sum of the four * w + pixel) / (1 + 4 w)`, with `w = -sqrt(amp) / mix(8, 5, s)` and `amp` the room the
3x3 neighbourhood leaves to black and white (`min(min, 2 - max) / max` over the cross plus the whole 3x3): soft detail
gains, a neighbourhood that already spans black to white is left as it is. The setting `s` is both CAS's sharpness and
the share of the result over the game's pixel, so the change grows from nothing at 0. Alpha is the game's.

The colour grade (`exposure`, `warmth`, `saturation`, `contrast`; nv-rs#665) comes after sharpening, per pixel. The frame
holds the game's display values (sRGB-encoded), so the first three work on linear light (the sRGB curve, IEC 61966-2-1)
and go back through it: exposure is a gain of `2^stops`; warmth a gain of `1 + 0.1 w` on red and `1 - 0.1 w` on blue (a
plain white-balance tilt, not a colour temperature model); saturation moves each channel from the pixel's Rec. 709
luminance by its factor, so the brightness stays. Contrast then works on the display value, `(v - 0.5) * k + 0.5`. Each
result is clamped to 0..1. With all four at their original values the grade is left out (the bytes are the game's);
tests: the grade's maths, and the shader against it on a synthetic picture, within one 8-bit step, alone and after
sharpening.

The film effects (`vignette`, `grain`) come last. The vignette darkens the linear light by `1 - 0.5 v r^4`, `r` the distance
from the middle of the frame with the corners at 1 (the width's share follows the frame's shape): the middle stays, the
corners lose up to half their light at 1. The grain adds one value to the three display channels, `n * 0.1 g * 4 l (1 - l)`:
`n` in `-0.5..0.5` an integer scramble of the pixel's place and the frame's number, `l` the pixel's Rec. 709 luma, so it
averages to nothing, spares black and white (the HUD's white text, black bars) and is strongest in the middle tones. It
changes every frame, and the same frame number gives the same grain in every run. Tests: the vignette's gains (the middle
1, the corners 0.5 at 1, in linear light), the grain's mean, range and clean ends, and the shader against the maths
alone and after sharpening and grading.

The lens fringe (`chromatic`, atlas `lens`) comes first, on the pixel itself: red is read from the point `1 + 0.006 c`
times as far from the frame's middle, blue from `1 - 0.006 c` times as far, each filtered from the four nearest pixels;
green stays. The middle has no fringe; at 1 a corner of a 2560-wide frame shows about 8 pixels of colour fringe.
Sharpening's neighbours stay the game's pixels. Tests: the sample points and the four-pixel filter in Rust, and the
shader against them alone and with sharpening and saturation, within one 8-bit step. The atlas's other lens effects
(flares, dirt) are not built.

`smaa` (nv-rs#615, atlas `aa`; `crates/d3d9-wgpu/src/smaa.rs`) comes before every other step, on the game's own pixels:
SMAA 1x ported to WGSL from iryoku/smaa (`SMAA.hlsl`, MIT; the notice is in the source file), its three passes as written
there: luma edge detection with local contrast adaptation, the blending weights from the orthogonal searches and the area
texture, and the neighbourhood blending. The levels are SMAA's presets: `low` threshold 0.15 and 4 search steps, `medium`
0.1 and 8, `high` 0.1 and 16 with corner rounding 25%, `ultra` 0.05 and 32 with corner rounding. SMAA's diagonal search is
not ported, so `high` and `ultra` smooth diagonal steps as orthogonal ones (as its `low` and `medium` do). The two lookup
textures are made at the first use by the rules of iryoku's generator scripts and checked byte for byte against iryoku's
textures in the tests. Like every step here it runs before the interface where the frame allows it (see "Pass slots"
below), so the HUD's text keeps its edges. Off, nothing is drawn.
Tests: the lookup textures against iryoku's, the area of a split pixel, the edge rule in Rust; on the GPU, the edges pass
against that rule texel for texel at `low` and `ultra`, a shallow staircase blended only along its edge and within its two
sides at every level, and a picture without edges left byte for byte. Cost: three full-screen passes (edges, weights with up
to 2 x 32 search reads where edges are, blend) while on; not measured with `nv-rs-scene bench` (the pull request says why).

`tonemap` (nv-rs#715, nv-rs#610, atlas `hdr-tonemap`; `crates/d3d9-wgpu/src/hdr_combine.rs`) is no step on the finished
frame: it goes into the game's HDR step, at the HDR seam (see "Pass slots" below), on the colour the step works out
from the scene, the adapted light and the bloom, before the step's own grade (the image-space modifier's saturation,
tint, brightness, contrast and fade) and before the target clips it. The game has no curve there (`game`, the default):
everything above 1 is cut off. `neutral` is Khronos' PBR Neutral tone mapper (its published specification: compression
from 0.76, desaturation 0.15; colours below the knee only lose the black offset of up to 0.04); `aces` is Krzysztof
Narkowicz' fit of the ACES film curve, `x (2.51 x + 0.03) / (x (2.43 x + 0.59) + 0.14)` clamped to 0..1, applied to the
step's colour as it is (no exposure factor of the port's); `reinhard` is `x / (1 + x)` per channel. The curves were made
for linear light; the step's colour is the game's own, display-encoded values scaled by its exposure, and is used as it
is (no evidence what the game's step works in). They therefore change the whole picture, not the highlights only:
`reinhard` maps 1 to 0.5, so it is darker. With the game's HDR off (the byte at `011f941e`, `bDoHighDynamicRange`) the
setting has no effect. Tests: the curves' maths (black stays black, each rises toward white, PBR Neutral keeps the darks
and compresses peaks under 1), the pass with each curve on the GPU against the Rust maths within 1.5 8-bit steps, the
presets (`game` in every one) and the host's reading. Owed: the picture in the game; cost: one full-screen pass in place
of the game's while a curve is chosen, not measured with `nv-rs-scene bench` (the pull request says why).

`bloom` (nv-rs#635, atlas `bloom`) goes into the same pass at the HDR seam: the game adds its bloom as
`max(bloom * 0.5 / m, 0)` (see "Pass slots"); the port multiplies that term by the setting, before the tone curve and the
grade. 0 leaves the scene's light alone, 1 is the game's (and with `tonemap` at `game` the game's own pass is drawn).
The bloom's size, threshold and blur (the image-space modifier's values) stay the game's. Tests: the term scaled alone
(0 removes it, 2 doubles it, a negative bloom stays out), the pass on the GPU at 0, 1 and 2.5 against the Rust maths,
the presets (1 in every one) and the host's reading. Owed: the picture in the game; cost as `tonemap`'s.

Tests (`present_fx.rs`): the maths in Rust (a flat patch stays flat, a soft step gets steeper and stays in 0..1, a
neighbourhood spanning black to white is unchanged, 0 is the game's pixel), and the shader on the machine's GPU against
that maths on a synthetic picture (within one 8-bit step at 0.3 and 1, byte-identical at 0, alpha untouched).
Cost: one full-screen pass of nine texel reads per pixel while `sharpen` is above 0; not yet measured with
`nv-rs-scene bench` (the pull request says why).
### Display (`display`)

How frames reach the screen (nv-rs#833); the picture is not changed. Each setting left at its original value keeps the
run's older keys as they were: `NV_PRESENT` and the game's present interval for the present mode
(`crates/d3d9-wgpu/src/window.rs`), `iFrameLimit` in `[nv-rs Display]` of `Fallout.ini` and `NV_FPS_LIMIT` for the
limit (`crates/host/src/fixes.rs`). A value set here wins over them, as the module settings win over the older AO and
shadow keys.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `vsync` | `game` (the game's interval and `NV_PRESENT`; off Windows the newest frame at each refresh), `on` (wgpu `Fifo`: wait for the refresh), `fast` (`Mailbox`: the newest finished frame at each refresh; `Fifo` where the surface lacks it), `off` (`Immediate`: each frame at once, may tear; `AutoNoVsync` where the surface lacks it) | `game` | next start (also whenever the swap chain is configured again: the window sized, lost or back) |
| `frame_limit` | 0 (none) to 360 frames a second | 0 (the run's own limit) | live |

`frame_limit` sets the limit the uncapped step waits for (`host::uncap`, the main timer's step): under the `vanilla` fixes
preset the game keeps its own pacing and the limit has no effect, as `iFrameLimit` has none there. In a menu the lower of
this limit and `MenuFrameLimit` holds; loading screens are not limited. The present mode is `d3d9_wgpu::vsync`, read by the
window's swap chain each time it is configured.

Tests: `the_vsync_setting_picks_the_present_mode` (each choice and its fallback on a surface without that mode),
`the_display_settings_replace_the_older_keys_only_when_set` (nothing set keeps the run's limit and mode; a set limit wins,
0 included), `the_display_is_the_game_s_unless_chosen` (every preset keeps both).
Not measured in the game (the pull request says why); the setting adds no work to a frame.

### Shaders (`shaders`)

The game makes each of its shaders by name (`SLS2001.vso`, `WATER033.pso`) from its shader package
(`Data\Shaders\shaderpackageNNN.sdp`) in `BSShader::CompileVertexShaderHLSL` (`00be0fe0`) and
`CompilePixelShaderHLSL` (`00be1750`). Shader packs (the Vanilla Plus shaders, LOD Flicker Fix, Blood Decal Fix) ship
compiled replacements under the same names in `Data\Shaders\Loose\` and need the NVSE plugin Shader Loader, which puts
that folder first. The engine loads no plugin DLL (ADR-0018).

`loose` (nv-rs#524, `engine_core::loose_shaders`): with it on, those two functions first open
`Data\Shaders\Loose\<name>` through the game's own file finder (loose files, archives and load order as the game sees
them); a good file is read whole and makes the shader, and the package, the time checks and the HLSL compile are skipped.
A missing or unreadable file leaves the game's steps, so with no loose shaders installed nothing changes. That is Shader
Loader's order (its `CreateShader`). The bytes go to the device as the package's do, so a pack's shader is converted and
cached as any game shader. What Shader Loader also offers other plugins (its exports, the image-space messages NVR uses)
is not here. Read when the shaders are made, so it applies from the next start. Off by default and under every preset:
turn it on for a mod that needs Shader Loader.

`reversed_depth` (nv-rs#533, `engine_core::reversed_depth`): the game's projection puts the near plane at depth 0 and the
far plane at 1, so a 24-bit depth buffer has most of its steps near the camera, and far land, far objects and the LOD's
overlapping shapes fight over the few left: far terrain flickers. The NVSE plugin LOD Flicker Fix (GPL-3.0, read and
reimplemented) turns the range round; with the setting on the engine makes the plugin's five changes itself: the
renderer's depth clear value 0 instead of 1 (`00e6b990`), the shader manager's depth bias +0.00002 instead of the exe's
-0.00002 (`00b4f710`), each depth function turned round in `NiDX9RenderState::SetRenderState` (`00e88780`: less and
greater, less-equal and greater-equal trade places), and the projection's depth terms in the camera set-up (`00e6c780`,
perspective and orthographic: the far plane at 0, the near plane at 1). The port's own steps that read the scene's depth
(ambient occlusion, the sun shadows' screen pass) read it back in the game's range. Like the plugin it needs Shader
Loader: the LOD Flicker Fix pack's loose shaders draw the sky and other far shapes at the reversed far plane, so the
setting is taken only with `loose` on (one log line says so otherwise). Off by default and under every preset; applies
from the next start. In the graphics atlas it is the capability "Far-view behaviour" (`far-behave`).

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `loose` | `false`, `true` | `false` | next start |
| `reversed_depth` | `false`, `true`; taken only with `loose` | `false` | next start |

## Pass slots: where the game's image space and interface meet (nv-rs#610)

Where a step on the picture can go, read from the translated frame (`crates/engine-fallout-misc/src/units/fallout_misc/`)
with the call sites checked in the exe's instructions. Addresses are FalloutNV.exe 1.4.0.525; names are the Xbox PDB's or the repo's.

The frame (`0086ff70`) picks the world or the menu frame (`008706b0`). The world frame (`00870bd0`, its variant `00870a00`)
borrows the scene target (`00872f50`), draws the world (`00873200`; the port's `engine_core::world_drawn` point follows,
where the ambient occlusion and the sun shadows run: `Insertion::AfterWorld`), then the water groups, the first-person arms
(`00875110`) and the water pass (`00875e40`). When the scene's image space is on (the gate `008709f0`), the main scene
image space (`00875fd0`, call site `008710e4`) runs the effect chain (`00b55ac0`, its only caller at `00876136`):
`00b97900` walks the image-space manager's effects in index order, each one that is active drawn by `00b97550` from the
chain's source into its target, source and target swapped after each. The menu frame (`008707c0`) and the variant reach the
same chain (`00870994`, `00870b89`). The frame then winds down (`00876850`: borrowed targets returned).

The HDR step is effect 1, `ImageSpaceEffectHDR` (`crates/engine-bs/src/units/bsshader/imagespaceeffecthdr.rs`,
`Render` at `00badb90`, active only with the byte at `011f941e` set and its data present). It takes the scene (its texture
1), steps it down into half-float targets (`D3DFMT_A16B16G16R16F`), works out the adapted light from the luminance, blurs
the bright part (the bloom) and, last, combines the scene, the bloom and the adapted light into the chain's target in one
pass (sub-effect 3 or 4, by the flag at `012005a2`): the tone curve and the bloom's strength are in that last pass. So a
tone curve or a bloom strength of the port's belongs before that combine, on the scene and bloom textures it binds, not at
the present, where the frame already holds display values.

The interface starts after the frame: back in `0086ff70`, after the HUD's update (`00709b40`), `Interface::Click`
(`007028b0`, call site `00870417`) draws the HUD and the menus through `InterfaceManager::Render` (`00713fb0`). The frame
ends and is presented at `00b6b730` (call site `0087055e`). Between the end of the effect chain and `00870417` only the
wind-down, the debug shader's set-up (`00b55a10`) and the HUD's update run, none of which draws into the picture in the
translation, so `00870417` is the one point where the whole 3D picture, after the game's image space, is finished and
the interface is not yet in it.

The target bound at `00870417`, read from the code: on the main path, the back buffer. The frame passes no target down to
the image space (0), so the chain's last active effect draws into an `ImageSpaceTexture` that holds no texture;
`ImageSpaceShader::Render` then begins its pass with `00b6b890(flags, 0)`, and `00b6b7d0` takes the null group as the
renderer's slot +0xc8, its default render-target group (the back buffer). After the chain the wind-down (`00876850`) calls
only `SetIndices` and `SetStreamSource` on the Direct3D device (slots +0x1a0 and +0x190 of the device `004dc020` answers
for the renderer `004a0e90` answers; the HDR step's slot +0x114 is `SetSamplerState` in the same numbering), the debug
shader's set-up and the HUD's update draw nothing, and neither `Interface::Click` nor `InterfaceManager::Render`
(`00713fb0`) begins a target group of its own: the interface draws into what the chain left bound. Other targets are
possible where the frame does not take that path: the image space off (the gate `008709f0`) or with no active effect, a
frame drawn into a target its caller gives (the variant `00870a00`, the 3D menus); the slot below therefore still checks
the bound target where it runs and leaves its steps to the present otherwise.

Not settled from the code alone (owed to a recording): the scene target's own format; whether the byte at `011f941e` is
the INI's `bDoHighDynamicRange` alone (other code reads it too).

The slot (nv-rs#609, `crates/d3d9-wgpu/src/pass_slots.rs`): the frame calls a port-added point right before `00870417`
(`engine_core::world_drawn::interface_starts`); on wgpu runs, while SMAA or a picture step is wanted, the platform records the
slot's word there (`engine_platform::d3d9real::want_interface_slot`), and otherwise nothing, so a run without them is the run
it was. The device then runs SMAA and the picture steps on the bound target if it is the back buffer (one colour target,
one sample), copies the result back into it and leaves them out at that frame's present; with any other target bound it
says so once in the log and the present runs them. The schema names the slot `before_interface` (`Insertion::BeforeInterface`).
Tests: `the_interface_starts_point_comes_right_before_the_interface` (the frame calls the point after the HUD's update, right
before `Interface::Click`, before the present), `the_steps_run_before_the_interface_only_on_the_back_buffer`,
`a_frame_runs_the_steps_once`, `the_word_is_no_direct3d_transform_and_no_other_port_word`. Owed: a frame recording that
confirms the back buffer bound at `00870417` (read from the code above; the install here is damaged).

The HDR seam (`crates/d3d9-wgpu/src/hdr_combine.rs`): the HDR step's last pass is the pixel shader
`ISHDRBLENDINSHADERCIN.pso` (sub-effect 3), or `ISHDRBLENDINSHADERCINAM.pso` (sub-effect 4, chosen by the byte at
`012005a2`), read from the game's shader packages (`sdp-convert`). Its textures are the chain's target (the effect's
texture 0), `Src0` (`s0`: `T3`, the bloom, the bright part stepped down and blurred, its alpha the light it was adapted
to), `DestBlend` (`s1`: the scene, `pTextures[1]`) and the adapted light (`s2`, not read by either shader); its
constants are set by the effect's parameter update (`00bae560`): `HDRParam` `c1` (`.x` from the effect's data +0x10),
the image-space modifier's cinematic values `c19`..`c22` (copied from the manager's constants block) and `c23`
(`UseAlphaMask`). Per pixel it works out `m = max(bloom.a, c1.x)` and `x = scene * c1.x / m + max(bloom * 0.5 / m, 0)`:
the scene scaled down where the adapted light is above `c1.x`, and half the bloom added. Then it grades `x`: saturation
about the luminance (`c19.x`, weights 0.299, 0.587, 0.114), tint (`c20`), brightness and contrast (`c19.w`, `c19.z`
about `c19.y`) and fade (`c22`); `CINAM` keeps the scene where its alpha is 0 and blends by `c23.w` elsewhere; alpha is
`c2.z`. There is no tone curve: `x` goes to the target as it is and an 8-bit target clips it at 1. The bloom's
strength is the constant 0.5 of the shader.

The port's point (`engine_core::world_drawn::hdr_combine`) runs right before that pass's render in `00badb90` (saying
which shader) and right after it. On wgpu runs, while a tone curve or bloom strength other than the game's is chosen,
the platform records the seam's word there (`engine_platform::d3d9real::want_hdr_seam`; otherwise nothing, so a run
without them is the run it was); the device then draws the pass itself, the game's maths above with the port's two
values (the bloom term times `post.bloom`, `x` through the `post.tonemap` curve before the grade), on the textures and
constants the game bound, and leaves the game's draw out. A pass it cannot take (several targets, a multisampled
target, blending on, an input missing or a cube) is the game's, said once in the log. Differences from the game's pass
when the port draws it: the scene is read at the pixel and the bloom between its four nearest texels at the same place
in the frame, where the game samples at its vertex shader's texture coordinates (`v1` plus the half-texel offsets it
sets), so the bloom may sit up to half a bloom texel apart. The schema names the seam `in_hdr_step`
(`Insertion::InHdrStep`). Tests: `the_hdr_seam_brackets_the_last_pass_only` (engine-bs: right before and right after
the last pass, once each, with the shader's byte), `the_original_pass_is_the_game_s_shader` and the other maths tests,
`the_shader_draws_the_pass_as_this_module_works_it_out` (the WGSL against the Rust maths on the GPU, every curve, three
bloom strengths, with and without the grade and the mask), `the_seam_draws_only_where_it_can`. Owed in the game: the
picture with each curve (the install here is damaged). The HDR step runs only with the byte at `011f941e` set; with it
off neither value has an effect.

## Pass slots: where the game's image space and interface meet (nv-rs#610)

Where a step on the picture can go, read from the translated frame (`crates/engine-fallout-misc/src/units/fallout_misc/`)
with the call sites checked in the exe's instructions. Addresses are FalloutNV.exe 1.4.0.525; names are the Xbox PDB's or the repo's.

The frame (`0086ff70`) picks the world or the menu frame (`008706b0`). The world frame (`00870bd0`, its variant `00870a00`)
borrows the scene target (`00872f50`), draws the world (`00873200`; the port's `engine_core::world_drawn` point follows,
where the ambient occlusion and the sun shadows run: `Insertion::AfterWorld`), then the water groups, the first-person arms
(`00875110`) and the depth pass for depth of field (`00875e40`: the accumulator's depth groups 0xb and 0xc into a
rendered texture cleared to white, through `00b65550`/`00b64a00`; earlier notes called it the water pass). When the scene's image space is on (the gate `008709f0`), the main scene
image space (`00875fd0`, call site `008710e4`) runs the effect chain (`00b55ac0`, its only caller at `00876136`):
`00b97900` walks the image-space manager's effects in index order, each one that is active drawn by `00b97550` from the
chain's source into its target, source and target swapped after each. The menu frame (`008707c0`) and the variant reach the
same chain (`00870994`, `00870b89`). The frame then winds down (`00876850`: borrowed targets returned).

The HDR step is effect 1, `ImageSpaceEffectHDR` (`crates/engine-bs/src/units/bsshader/imagespaceeffecthdr.rs`,
`Render` at `00badb90`, active only with the byte at `011f941e` set and its data present). It takes the scene (its texture
1), steps it down into half-float targets (`D3DFMT_A16B16G16R16F`), works out the adapted light from the luminance, blurs
the bright part (the bloom) and, last, combines the scene, the bloom and the adapted light into the chain's target in one
pass (sub-effect 3 or 4, by the flag at `012005a2`): the tone curve and the bloom's strength are in that last pass. So a
tone curve or a bloom strength of the port's belongs before that combine, on the scene and bloom textures it binds, not at
the present, where the frame already holds display values.

The interface starts after the frame: back in `0086ff70`, after the HUD's update (`00709b40`), `Interface::Click`
(`007028b0`, call site `00870417`) draws the HUD and the menus through `InterfaceManager::Render` (`00713fb0`). The frame
ends and is presented at `00b6b730` (call site `0087055e`). Between the end of the effect chain and `00870417` only the
wind-down, the debug shader's set-up (`00b55a10`) and the HUD's update run, none of which draws into the picture in the
translation, so `00870417` is the one point where the whole 3D picture, after the game's image space, is finished and
the interface is not yet in it.

Not settled from the code alone (owed to a recording): which target is bound at `00870417` (the chain's last target is the
one the frame passes down, 0 on the main path, so by reading the back buffer); the scene target's own format; whether the
byte at `011f941e` is the INI's `bDoHighDynamicRange` alone (other code reads it too). The slot below therefore checks the
bound target where it runs.

The slot (nv-rs#609, `crates/d3d9-wgpu/src/pass_slots.rs`): the frame calls a port-added point right before `00870417`
(`engine_core::world_drawn::interface_starts`); on wgpu runs, while SMAA or a picture step is wanted, the platform records the
slot's word there (`engine_platform::d3d9real::want_interface_slot`), and otherwise nothing, so a run without them is the run
it was. The device then runs SMAA and the picture steps on the bound target if it is the back buffer (one colour target,
one sample), copies the result back into it and leaves them out at that frame's present; with any other target bound it
says so once in the log and the present runs them. The schema names the slot `before_interface` (`Insertion::BeforeInterface`).
Tests: `the_interface_starts_point_comes_right_before_the_interface` (the frame calls the point after the HUD's update, right
before `Interface::Click`, before the present), `the_steps_run_before_the_interface_only_on_the_back_buffer`,
`a_frame_runs_the_steps_once`, `the_word_is_no_direct3d_transform_and_no_other_port_word`. Owed: a frame recording that
shows the back buffer bound at `00870417` (the install here is damaged, see the pull request). Tone mapping and bloom
strength need the second seam, inside the HDR step before its combine pass; not built yet.

## The effect chain (nv-rs#289, #609, #623)

`crates/d3d9-wgpu/src/effect_chain.rs` holds the port's passes as one ordered list per pass slot. Each pass declares, as
data (`effect_chain::Spec`): its slot, what it reads (`colour`, `depth`, `normals`, `motion`, `previous_frame`,
`exposure`), the passes it runs after and before (by name; a name not registered is no constraint), whether it owns its
slot alone, and the switch read at each frame that says whether it is wanted (its module's settings). The order follows
the constraints, else the order of registration; a cycle, a name twice or a second pass in a slot owned alone is refused
when the chain is made. A pass whose input the frame lacks at its slot is skipped and said once in the log (no slot offers
depth yet: Depth Resolve, nv-rs#520, adds it). A pass not wanted in a frame frees what it made (its targets and pipelines)
and is made again when it is switched on, with no new device; with no pass wanted nothing is drawn and the frame is the
game's, byte for byte.

The built-in passes are SMAA (`smaa`) and the picture steps (`picture steps`: sharpening, grading, film, lens fringe), both
before the interface, the picture steps after SMAA. The settings schema declares each pass under the same name with its
slot and inputs (`Owns::Pass { name, at, reads }`, in the JSON description `{"pass":..,"at":..,"reads":[..]}`); a host
test refuses a chain pass that no module declares with the same slot and inputs. A later effect registers in
`effect_chain::built_in` and its module's `owns`, not as a call of its own in the device. Not moved yet: the ambient
occlusion and the sun shadows (after the world) still run through their own markers.

Tests: `after_and_before_order_the_passes`, `passes_keep_their_registration_order_without_constraints`,
`a_cycle_is_refused`, `a_name_twice_is_refused`, `an_exclusive_slot_has_one_owner`,
`an_empty_chain_and_a_chain_of_unwanted_passes_leave_the_frame_byte_for_byte` and
`the_passes_run_in_order_and_switch_on_and_off_between_frames` (on the GPU: 100 frames off, its frame freed once),
`a_pass_reads_something_and_has_a_name_of_its_own` (fork-gfx),
`every_pass_of_the_effect_chain_is_declared_by_a_graphics_module` (host).

## Readable depth: RESZ (nv-rs#683)

The layer takes AMD's RESZ request (`crates/d3d9-wgpu/src/resz.rs`): `D3DRS_POINTSIZE` set to `0x7fa05000` draws the bound
depth surface's depth into level 0 of the depth texture at sampler 0 (an `INTZ` texture), the point size kept; a
multisampled depth surface gives its sample 0. wgpu copies no 24-bit depth, so the copy is a full-screen draw writing
`frag_depth`; the stencil is not copied. Nothing bound, no single-sampled depth texture at sampler 0, or a multisampled
depth surface that cannot be read yet: the request does nothing and the log says why once (the last also makes the
multisampled depth surfaces readable for the next frames, as the new lighting does). This is the layer half of Depth
Resolve (nv-rs#520); its engine seams (the game's depth texture answered by the copy, the depth-of-field depth pass
`00875e40` left out) are not built yet. Tests: `the_scene_s_depth_arrives_in_the_depth_texture_single_and_multisampled`
(on the GPU, 32-bit float depth with and without stencil, one and four samples),
`the_copy_wants_a_readable_depth_surface_and_a_single_sampled_depth_texture`,
`the_request_is_no_point_size_and_no_other_driver_word`.

## Scripted runs

- `NV_GFX_PRESET=modern`: a preset for the run (wins over the file's).
- `NV_GFX=ao.enabled=true,ao.quality=high,shadows.enabled=true`: values for the run, over everything; a layer may lead
  (`cell.GSDocMitchellHouse.ao.enabled=false`).
- `NV_GFX_FILE=PATH`: a settings file for the run.

A misspelt preset or a malformed `NV_GFX` stops the start with one line. With the scene tool, one invocation draws the
same places with several settings: `--variant NAME` with `--variant-env NAME:NV_GFX_PRESET=modern` (the variant's own
environment, over `--env`):

```
nv-rs-scene run --places docs/fork/scenes/mojave-far.toml --out OUT --variant original \
  --variant modern --variant-env modern:NV_GFX_PRESET=modern --game-lock "$GAME" --label gfx --who gfx ...
```

## Cost

Measured 2026-11-23 with `nv-rs-scene bench --suite quick` (exclusive game lock, 120 warm-up frames, three passes of 600
frames, the median), `play-opt` build, 2560x1440, offscreen, one machine (an 8-core desktop processor and a high-end desktop
graphics card, CPU governor `powersave`, the card's clocks on automatic). Two measures:

- **Frame time** (`avg_ms`): what the player feels. At these places the frame is bound by the processor (the game's own
  draws), and no level of either module changed it by more than the run-to-run noise (about 0.5 ms), on the plain game and
  on a 312-mod profile, with one exception: shadows `high` at Goodsprings on the plain game, 8.6 ms against 5.5 ms.
- **The card's time** (`NV_WGPU_GPU_TIMES=1`, mean over the timed frames of the five places): the effect's own step, and
  the total. The card runs at a low clock while it is mostly idle, so these totals move by up to 1.5 ms between runs of
  similar work; the step times are the steadier number.

| Level | Frame time, plain game (mean of 5 places) | Frame time, 312-mod profile | Card: the step itself | Card: total, plain / modded (original 0.98 / 1.12) |
| --- | --- | --- | --- | --- |
| `original` | 6.15 ms | 9.49 ms | none | 0.98 / 1.12 |
| `ao` low | 6.10 | 9.27 | 0.20 to 0.34 | 2.44 / 1.58 |
| `ao` medium | 6.09 | 9.27 | 0.33 to 0.35 | 2.39 / 2.89 |
| `ao` high | 6.36 | 9.25 | 0.23 to 0.28 | 1.24 / 2.10 |
| `shadows` low | 6.17 | 9.33 | maps 0.08 to 0.17 | 1.40 / 2.70 |
| `shadows` medium | 6.18 | 9.39 | maps 0.04 to 0.55 | 1.14 / 2.81 |
| `shadows` high | 6.81 | 9.23 | maps 0.36 to 1.00 | 2.71 / 2.00 |
| `modern` | 6.19 | 9.25 | 0.40 + 0.24 | 1.34 / 2.45 |
| `performance` | 6.13 | 9.10 | 0.13 to 0.14 | 1.09 / 1.25 |

For the `Modern` target (8.3 ms a frame at 1440p with a 312-mod profile): the effects of `modern` fit in about 1 ms of the
card's time, and the card is not what limits the frame. On the modded profile the frame itself is already 9.5 ms on
average (12.8 ms on the Tops casino floor, 11.4 ms at Novac) with every effect off. The processor's share of the frame is
what the target needs next.
