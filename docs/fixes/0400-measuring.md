## Measuring

`NV_FRAME_LOG=FILE` writes a line per main frame (clock, step, Havok accumulator, player position)
without a per-call cost, so the frame rate stays the player's. The game's own `iFPSClamp` INI line
(`[General]`, 1 to 199) gives exact frame steps at any wall rate, which is how a recording sees a
high frame rate's steps: a trace itself holds the game near 30 frames a second.

`NV_LOCK_STATS=FILE` (real threads only) writes a line per main frame with the game clock and how long
the main thread and the other game threads waited that frame for the kernel lock, for critical
sections, for events, semaphores and threads, and in sleeps, how often a section leave woke waiters, and
how long the host held the kernel lock before the frame (joined with `NV_FRAME_LOG` by the clock), then
how long main waited in the frame-end barrier (`barrier_us`) and the waits for the Direct3D device lock,
main's and the other threads' (`main_device_*`, `game_device_*`). Beside it, `FILE.sites` lists, for each
frame in which main's sleeps and object waits passed 50 ms, those sleeps and waits and the other threads'
by the exe function that made them (the caller of `Sleep` or the wait), with the sleep's milliseconds,
the first handle main waited on, or the thread's id. `NV_FRAME_LOG`'s column `qpc` is the Windows
performance counter, for an outside sampler's timestamps. Its delay columns give the input delay: when the
frame polled the controls (`poll_qpc`), its Present's number (`present`), the last Present the renderer
carried out (`shown`, `shown_qpc`), and that frame's time from its poll to its Present carried out
(`input_to_present_us`); every 1000 frames a `# input to present` line gives the median and the 95th
percentile since the last one.

The hitch log (on in every run; `NV_HITCH_LOG=0` turns it off; `crates/host/src/hitch_log.rs`) writes one `hitch:`
line for each frame of at least 8 ms (6 ms where the median is under 4 ms) and twice the median of the last 128 frames that were not loading screens
(at most 20 lines in any 10 s): the frame against the typical one (`big` from 16 ms), the player's cell, the
frame's stages (`NV_STAGE_TIME`'s points, timed with the log on: about ten clock reads a frame), the one-off work
counted in it (files opened and bytes read on main, main's waits for other threads, locks, the render thread and
in Present, guest heap blocks, Direct3D objects created and bytes uploaded, pipelines and shader modules made,
sound buffers, cells attached and detached, saves, loads, script compiles: `crates/engine-core/src/hitch.rs`,
`crates/d3d9-stream/src/hitch.rs`) and a plain-word guess of the main cause. When the game's frame tail (main after
`WaitForThreads`) is 2 ms or more, the line splits it at its parts in the order main runs them: the AI tasks (the
projectiles and explosions, the actors' animation scene graphs, the detection lists, the actors' process and
ragdolls, the Pip-Boy and child attaches, the first task queue's drain, whose tag 0x04 task, the physics results
applied, is split into the actors' Havok sync, the node updates and the cells' update, the queued node updates,
the rest), the delayed script actions, the secondary task queue's end input, drain and begin input (the tasks run by
kind, the time outside them and the turns spent waiting for another thread's input), the queued menu open and
prints, the 256-step free-list sort (its pool and free list), and the rest, and how much of it main spent on the
processor (its own clock: Windows on x86-64, Linux and macOS) (a clock read at each part and two for each drained task). When the
host's time between two frames is 2 ms or more, the line splits it the same way: the hitch log's own line, the frame
log, an F12 report's place, the host's own steps and its hand-over to main, main's thread waking, main taking the
platform lock back, and the game's window messages and its loop to `OnIdle` (how many messages the game's procedure
ran, their time and the longest by name) (a clock read at each part and two for each message). Main's time inside the guest heap and in each script run is timed only with `NV_HITCH_HEAP=1` (two
clock reads a block or a run). An F12 report carries the session's last 1000 lines as `hitches.txt`. It changes nothing in the game.

`NV_STAGE_TIME=1` with `NV_FRAME_LOG` adds columns to each line (`crates/engine-core/src/stage_time.rs`, a
measuring aid for the drawing thread): the frame's stages on main (`st_u` to `st_p2`, between OnIdle's entry,
`Main::Swap` around the frame's draw, the world draw's cut and end, and `WaitForThreads`; `st_cut_to_idle` and
`st_draw_end_to_idle`), each step of the drawing sequence after the world pass by its exe function, the world
draw's two halves wherever they run, and with the drawing thread on its job's own time and main's wait at each
join by the join's exe function. Microseconds and calls per column; the stages that end at the next OnIdle land in
the next frame's line. Each point counts once a frame, the first time, and a draw nested in the frame's draw does
not move it: a second draw sequence in a frame (a save's screenshot, a menu opened in the frame's tail) adds to the
steps' columns but not to the stages, so in a frame whose step columns show `_n` above 1 the steps do not add up to
the stages. Off, each mark is one load.

`NV_PHYS_BLEND_LOG=FILE`, with the smooth physics drawing on (say `NV_PRESET=fixes`: the variable pins
vanilla otherwise), writes per drawn frame each free body's node as the original draws it and as the
fix draws it, with the drawing time and the world's last step end; `NV_SHOT_FRAMES=FROM-TO` limits
`NV_SHOT` to those presents, so a short stretch can be taken every frame.

