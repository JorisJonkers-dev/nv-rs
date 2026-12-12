# Display (`display`)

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
