## Choosing

| Where | What | Who |
| --- | --- | --- |
| The run's `Fallout.ini`, `[nv-rs General]`, `[nv-rs Display]`, `[nv-rs Threads]` and `[nv-rs Fixes]` | `sPreset=fixes` or `vanilla`; `bBorderless`, `iFrameLimit=n`, `iMenuFrameLimit=n`; `bSteppedThreads`, `bRenderThread`, `bNotBackground`; a fix's own line (`bUncap=0` or `1`, ...: `distribution/nv-rs-sections.ini`), which turns that fix alone on or off without making the run a test; a commented line leaves it to the preset. Read only in a launcher's play run (`NV_SETTINGS` set) that is no test | The player |
| `userdata\settings.ini` (older previews' Settings.cmd; today's only before Play.exe's first start) | `Preset=fixes` (the default) or `Preset=vanilla`; `FrameLimit=n` (0: none); `MenuFrameLimit=n` (120 when missing or empty, 0: none of its own). Play.exe moves it into both profiles' `Fallout.ini` at its next start and renames it `settings.ini.migrated`. While it is there Play.exe moves it in at every start, its lines winning over the files (PLAYTESTING.md, "The game's Fallout.ini"), and the game reads these three lines of it itself, each only when neither `Fallout.ini` nor a variable sets it | The player |
| `NV_PRESET=fixes` or `vanilla`, `NV_FRAME_LIMIT=n`, `NV_MENU_FRAME_LIMIT=n` | Over the files | Tests, scripts |
| `NV_UNCAP=0` or `1`, and each fix's own variable below | That fix alone; with no `NV_PRESET` the rest of the run is vanilla | Gates, tests |
| A recording or scripted run: `NV_TRACE_LIST`, `NV_MOVE_KEYS`, `NV_MOVE_MOUSE`, `NV_SOUND_RECORD`, `NV_SHOT`, `NV_FRAME_LOG`, the probes and `*_CHECK` switches (the list is `TEST_VARIABLES` in `fixes.rs`), with no `NV_PRESET` | Vanilla; and, with no `NV_THREADS`, stepped threads whatever the play default is (`Choice::threads`); with no `NV_RENDER_THREAD`, no render thread (`Choice::render_thread`); with no `NV_BORDERLESS`, the window as the game makes it (`Choice::borderless`) | A script that was never told about the preset or the threads still measures the original, and doesn't change when a play default does. `NV_SAVE_OUT` (the preview launcher's) does not pin |
| `NV_SETTINGS=FILE` | The settings file, when it isn't `settings.ini` beside the program or in the folder above it | Launchers |

It is read once at start-up and bound before the first frame (`fixes::install`): the log's `Preset ...`
line says what the run is. Anything it can't read stops the start with a message. A settings file with a UTF-8 mark or in UTF-16 (PowerShell 5.1's `>`) is decoded; one that exists and can't be read stops the start, unless `NV_PRESET` is set, which beats the file whatever it holds. `Host::start` runs
vanilla, for tests and tools; the viewer reads the choice and calls `Host::start_with`.

Anything that compares with the original says `NV_PRESET=vanilla`. Speed gates say `NV_PRESET=vanilla
NV_UNCAP=1` as before.

The game's threads are not part of the preset. In play they run side by side on their own cores
(`fixes::PLAY_THREADS`); `bSteppedThreads=1` in `Fallout.ini`'s `[nv-rs Threads]` (the launcher's Settings,
"Game threads": "One at a time") runs them one at a time, the fallback. A test or scripted run without
`NV_THREADS` runs them stepped whatever play's default is (the table above).

The render thread isn't part of the preset either: it changes where the real Direct3D 9 calls are
made, not which calls or in what order. In play they are made on a render thread of their own
(`fixes::PLAY_RENDER_THREAD`, since measure/render-thread: town +14%, the crowded main street +16%;
#347); `bRenderThread=0` in `Fallout.ini`'s `[nv-rs Threads]` (the launcher's Settings, "Drawing thread":
"Main thread") makes them on the game's threads, as the original does, the fallback. A test or scripted
run without `NV_RENDER_THREAD` makes them on the game's threads whatever play's default is.

Nor is the "not background" request to Windows (`fixes::PLAY_NOT_BACKGROUND`, crates/qos, since 2026-11-17): a
platform matter, not a game fix, so it is on in every run and every preset, the original-behaviour one too. Windows
is asked not to slow the program down or move it to the slower cores while its window is not the active one
(execution-speed throttling off and timer requests honoured, for the process and each thread the port starts); a
hidden run without it once ran about a third slower, every part of the frame alike (PR #663). `bNotBackground=0` in
`Fallout.ini`'s `[nv-rs Threads]` or `NV_NOT_BACKGROUND=0` lets Windows decide (it saves power and heat with the
game in the background).

The borderless window isn't part of the preset either. In a launcher's play run (`NV_SETTINGS` set
and no test: the run that reads `Fallout.ini`'s sections) the game's window has no frame and fills
the screen (`fixes::PLAY_BORDERLESS`; the maintainer, 2026-11-09); `bBorderless=0` in `Fallout.ini`
(the launcher's Settings, "Display mode": "Window") keeps the window as the game makes it. Every other run
keeps that window too unless its `NV_BORDERLESS=1` says otherwise: a test, a scripted or measured
run, and a start no launcher made. So a run in the background never covers the screen, and no
recording or measurement changes with play's default. The default is the host's alone: its table
`crates/host/data/game_ini.tsv` is held to `PLAY_BORDERLESS` by a test, and the generated sections
and Play.exe take the value from the table.

Nor is the game's brightness in the window (the maintainer, 2026-11-23). The game sets its
brightness (`fGamma`, the Display menu's slider) as Direct3D 9's gamma ramp, which the original
shows only in exclusive full screen; nv-rs always shows the game in a window, so the slider did
nothing. On wgpu the frame shown in the window now goes through the game's ramp, in every preset
(`crates/d3d9-wgpu/src/ramp.rs`). At the default `fGamma` 1.0 the ramp changes nothing and the
picture is the same bit for bit. Comparisons are not affected: the captures and F12 reports read
the back buffer, which never has the ramp. The Direct3D 9 renderer still shows no brightness in a
window, as the original.

