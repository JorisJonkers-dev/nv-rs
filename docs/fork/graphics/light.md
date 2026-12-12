# Light balance (`light`)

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
