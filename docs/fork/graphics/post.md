# Picture (`post`)

Steps on the finished frame (`crates/d3d9-wgpu/src/present_fx.rs`), before the dithered last step
(`textures.dither`) and before the port's own overlays (F10, F11). Not in the original game. With every value at 0 the
step is left out and the frame is the game's, byte for byte; nothing is drawn. They run in the pass slot before the
interface (see "Pass slots" in [GRAPHICS.md](../GRAPHICS.md)): after the game's image space and before its HUD and menus, written back into the back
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
textures in the tests. Like every step here it runs before the interface where the frame allows it (see "Pass slots" in
[GRAPHICS.md](../GRAPHICS.md)), so the HUD's text keeps its edges. Off, nothing is drawn.
Tests: the lookup textures against iryoku's, the area of a split pixel, the edge rule in Rust; on the GPU, the edges pass
against that rule texel for texel at `low` and `ultra`, a shallow staircase blended only along its edge and within its two
sides at every level, and a picture without edges left byte for byte. Cost: three full-screen passes (edges, weights with up
to 2 x 32 search reads where edges are, blend) while on; not measured with `nv-rs-scene bench` (the pull request says why).

`tonemap` (nv-rs#715, nv-rs#610, atlas `hdr-tonemap`; `crates/d3d9-wgpu/src/hdr_combine.rs`) is no step on the finished
frame: it goes into the game's HDR step, at the HDR seam (see "Pass slots" in [GRAPHICS.md](../GRAPHICS.md)), on the colour the step works out
from the scene, the adapted light and the bloom, before the step's own grade (the image-space modifier's saturation,
tint, brightness, contrast and fade) and before the target clips it. The game has no curve there (`game`, the default):
everything above 1 is cut off. `neutral` is Khronos' PBR Neutral tone mapper (its published specification: compression
from 0.76, desaturation 0.15; colours below the knee only lose the black offset of up to 0.04); `aces` is Krzysztof
Narkowicz' fit of the ACES film curve, `x (2.51 x + 0.03) / (x (2.43 x + 0.59) + 0.14)` clamped to 0..1, applied to the
step's colour as it is (no exposure factor of the port's); `reinhard` is `x / (1 + x)` per channel. The curves were made
for linear light, and the step's colour holds the game's display-encoded values scaled by its exposure, so a curve works
on linear light: the colour goes through the sRGB curve (IEC 61966-2-1, continued past 1) to linear light, through the
curve, and back. They still change the whole picture, not the highlights only: `neutral` takes its black offset of up to
0.04 from every tone, `aces` lifts the middle tones, `reinhard` maps every tone below. With the game's HDR off (the byte at
`011f941e`, `bDoHighDynamicRange`) the setting has no effect. Tests: the curves' maths (black stays black, each rises
toward white, PBR Neutral keeps the darks and compresses peaks under 1), the conversion to linear light and back
(`a_curve_works_on_linear_light_and_gives_display_values`), the pass with each curve on the GPU against the Rust maths
within 1.5 8-bit steps, the presets (`game` in every one) and the host's reading. Owed: the picture in the game; cost: one
full-screen pass in place of the game's while a curve is chosen, not measured with `nv-rs-scene bench` (the pull request
says why).

No preset chooses a curve, `modern` neither (decided 2026-12-12; measured again with the curves on linear light the same
day; the rule: a curve only if the light the game clips keeps detail and mid-grey moves by less than a step an eye sees,
about one unit of CIE lightness L\*). The pass drawn on the GPU (Metal) into an 8-bit target, a grey ramp from 0 to 4
times white, no bloom, plain grade:

| Curve | 0.18 comes out as (8-bit) | 0.5 comes out as | Change of L\* at 0.5 | Different codes for 1 to 4 | Codes at 1, 2, 4 |
| --- | --- | --- | --- | --- | --- |
| `game` | 46 | 128 | 0 | 1 | 255, 255, 255 |
| `neutral` | 15 | 116 | -4.74 | 16 | 240, 254, 255 |
| `aces` | 35 | 154 | +10.02 | 24 | 232, 253, 255 |
| `reinhard` | 45 | 117 | -4.35 | 64 | 188, 235, 251 |

Every curve keeps some detail above white, and every curve moves mid-grey by more than four visible steps, on linear
light as on the display values (there `neutral` was -4.35, `aces` +11.15, `reinhard` -17.44): the curves themselves move
it (PBR Neutral's black offset, the ACES fit's lift, Reinhard's division), not the space they work in. On linear light
`neutral` also darkens the shadows more (0.18 to 15 of 255) and reaches white sooner. The five pictures in
`docs/fork/images/` (the game's finished 8-bit frames, 1024 wide) through the same pass: as they are, the pixels the game
does not clip move by 3.2 to 8.3 L\* on average under `neutral`, 3.3 to 6.5 under `aces` and 0.02 to 4.5 under `reinhard`
(up to 23.8 for a pixel); at twice the brightness, where the game's pass puts 39% to 48% of the three daylight frames at
white, `neutral` keeps 6 to 12 times as many different colours there (6273 against 1022, 14951 against 1260, 8053 against
741) and moves the rest by 4.8 to 7.0 L\* on average. The test `every_curve_keeps_the_highlights_and_moves_mid_grey_visibly`
holds the ramp's result and fails when a curve stops moving mid-grey visibly; the pictures' numbers come from the ignored
test `pictures_through_each_curve` (raw 8-bit RGB files in `NV_TONE_PICTURES`). A curve that could be a preset's would
have to leave the tones under its knee where they are (no offset, no lift), which none of the three does.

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

**The time word eye adaptation reads (`011f9410`, settled; no behaviour change).** The word is the second of four
`float`s at `011f940c` that the timer update fills each frame: `0086f260` calls `0086f330`, which stores
`ShaderTimer(i)` (`0086a480`, the callback `0086bf70` puts at `011f91f0` through `0086bff0`) for `i` = 0..3 with an
indexed store (`fstp [edx*4 + 011f940c]` at `0086f374`), which is why no write naming `011f9410` exists. Index 1 is the
timer's seconds of the last frame (`0084d030` on the frame timer `011f6394`, its `float` +0xc), 0 while a menu is open;
index 0 (`011f940c`) is the game hour in seconds, 2 the milliseconds as seconds, 3 the frame seconds without the menu
check. So its seven readers work per frame: the adaptation constant (`00bae5e9`) is `clamp(seconds * 15, 0, 1)`, which
saturates when a frame takes longer than 1/15 s (below 15 frames per second); the depth of field's constant 3
(`00bd66c0`) divides by `seconds * 30`, one 30th-of-a-second frame as unit; the water displacement (`00ba0943`) adds it;
`00b9b7f5`, `00b9b996` and `00b9bace` truncate it to an integer. It is not `fEyeAdaptSpeed:BlurShaderHDR`. Read with the
exe's instructions at those addresses and the port's translations of `0086f330`, `0086a480` and `00452e70` (the getter of
the first two words).
