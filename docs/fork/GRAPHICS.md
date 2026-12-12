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

The settings of each module, one file per module under [`graphics/`](graphics/). The list is generated from the
modules (`cargo test -p fork-gfx the_graphics_doc_index`; `NV_BLESS=1` rewrites it): a new module adds its file.

<!-- graphics-index -->
- [Ambient occlusion (`ao`)](graphics/ao.md)
- [Sun shadows (`shadows`)](graphics/shadows.md)
- [Light balance (`light`)](graphics/light.md)
- [Water (`water`)](graphics/water.md)
- [World (`world`)](graphics/world.md)
- [Textures (`textures`)](graphics/textures.md)
- [Picture (`post`)](graphics/post.md)
- [Display (`display`)](graphics/display.md)
- [Shaders (`shaders`)](graphics/shaders.md)
<!-- end graphics-index -->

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

## The effect chain (nv-rs#289, #609, #623)

`crates/d3d9-wgpu/src/effect_chain.rs` holds the port's passes as one ordered list per pass slot. Each pass declares, as
data (`effect_chain::Spec`): its slot, what it reads (`colour`, `depth`, `normals`, `motion`, `previous_frame`,
`exposure`), the passes it runs after and before (by name; a name not registered is no constraint), whether it owns its
slot alone, and the switch read at each frame that says whether it is wanted (its module's settings). The order follows
the constraints, else the order of registration; a cycle, a name twice or a second pass in a slot owned alone is refused
when the chain is made. A pass whose input the frame lacks at its slot is skipped and said once in the log (depth is offered once the
frame has a depth copy, see "Readable depth" below). A pass not wanted in a frame frees what it made (its targets and pipelines)
and is made again when it is switched on, with no new device; with no pass wanted nothing is drawn and the frame is the
game's, byte for byte.

The built-in passes are SMAA (`smaa`) and the picture steps (`picture steps`: sharpening, grading, film, lens fringe), both
before the interface, the picture steps after SMAA. The settings schema declares each pass under the same name with its
slot and inputs (`Owns::Pass { name, at, reads }`, in the JSON description `{"pass":..,"at":..,"reads":[..]}`); a host
test refuses a chain pass that no module declares with the same slot and inputs. A later effect registers in
`effect_chain::built_in` and its module's `owns`, not as a call of its own in the device. Not moved yet: the ambient
occlusion and the sun shadows (after the world) still run through their own markers.

With `NV_WGPU_GPU_TIMES=1` each pass of the chain has a timed span of its own, named after the pass (`smaa`,
`picture steps`): the timing line lists them after the fixed kinds, each with its time a frame. The timestamps go in
the frame's encoder between the passes ([`effect_chain::PassTimer`]), so a driver that times passes only (no
timestamps between them) does not time the chain, and the line says so. Up to eight passes are listed by name; a
ninth is counted with the other work.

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
Resolve (nv-rs#520); its engine seams are the setting `shaders.depth_resolve` ([graphics/shaders.md](graphics/shaders.md)),
one of them built so far: the depth texture the copy would fill is not answered to the game yet.

The copy is the effect chain's depth input: in a frame that made one, the device passes its view to the chain's slots
as `Frame.depth` (the before-interface and at-present slots), so a pass that reads `depth` runs there; in a frame
without one the pass is skipped and said once, as before. The depth is the one the copy took when the request was
made: draws after it (the first-person arms, the HUD) are not in it. The view is held until the frame's present has
run the chain (`Device::depth_copy`). Tests: `the_scene_s_depth_arrives_in_the_depth_texture_single_and_multisampled`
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
