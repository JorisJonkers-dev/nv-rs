# World (`world`)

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
