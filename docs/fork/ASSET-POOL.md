# The asset services pool (`fork-assets`, nv-rs#254)

Fork-only, std only. A few persistent host threads that the platform layer hands pure work to and joins: a texture
level's bands, a sound decoded ahead, an archive's bytes read ahead. The game's own threads (main, the loading threads
`BSTaskThread`, the audio thread) keep every call they make; only the host work inside a call moves.

## What it may change and what it may not

A job is a function of the bytes it was given. Its answer is the same bytes on any thread and at any time, so moving
it changes when and where the work runs, never what the game receives. Each consumer proves that in its own crate
(byte comparison of the pool path against the inline path) and keeps the inline path as the fallback:
`NV_ASSET_POOL=off` puts every consumer back on the path it had before the pool. The pool never runs game code and never
touches guest memory: a consumer copies what it needs out of guest memory before it hands work over and writes the
answer back on the game thread after the join.

## Shapes

| Call | Use |
| --- | --- |
| `Pool::bands(n, f)` | `f(0)` .. `f(n - 1)` on the workers and the calling thread; returns when all ended. Replaces a `std::thread::scope` that started a thread per band |
| `Pool::spawn(priority, f)` -> `Job` | One job. `Job::join` runs it on the joining thread when no worker started it, else waits; `try_take` answers a finished one; dropping an unstarted `Job` drops its work unrun |
| `Pool::spawn_detached(priority, f)` | One job nobody joins (a sound decoded ahead, each batch queueing the next); it tells its readers itself how it ended |

`Priority::Now` jobs (somebody waits soon: bands) go before `Priority::Ahead` jobs (read-ahead, decode-ahead). The caller
of `bands` takes bands itself, and a join steals an unstarted job, so a busy pool slows a call down to the inline speed
at worst and never deadlocks it, also for bands started from a band. A panic in a job or band comes out at the join or
at the end of `bands`; the worker goes on.

## Switch

`NV_ASSET_POOL`: unset, `auto` or `on`: the hardware threads less four (the main thread, the device thread, the queue
thread and one loading thread, the threads `NV_PERF`'s thread line shows busy in play; a sizing choice, not a measured
optimum), at least one; a number: that many workers (at most 64); `off`, `0`, `none`, `false`: no pool. Read once,
when a consumer first asks; the workers start then. Not a test variable (`host::fixes::TEST_VARIABLES`): nothing the
game sees depends on it.

## Consumers

One pull request each, each with a byte-comparison test in the crate that owns the code and a measurement:

| Consumer | Today | With the pool | State |
| --- | --- | --- | --- |
| Texture levels (`d3dx-tex`, the mip filter's and the resampler's bands) | a `std::thread::scope` per level, a thread started per band | `Pool::bands` | next |
| Sound decode ahead (`engine-platform` `vorbisfile.rs`) | a host thread started per opened sound (`nv-vorbis-ahead`) | a pool job per batch, parked when far enough ahead | planned |
| Archive reads (`engine-platform` `files.rs`) | the game's `ReadFile` on the archive, on the calling game thread | read-ahead of the next archive bytes as an `Ahead` job, taken when the game's read matches | planned |

## Measured

`cargo bench -p fork-assets --bench bands` (`benches/bands.rs`): splitting work into bands with `std::thread::scope` (a
thread started per band, the texture callers' way) against `Pool::bands`, microseconds a call, best of five. Apple
M4 Max (Mac16,6), macOS, 16 hardware threads, pool of 12; other builds were running on the machine, so read the
direction and rough size, not the last digit.

| Bands | Work a band | Scoped threads | Pool | One thread |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 1 KB pass | 13.7 | 3.1 | 0.0 |
| 2 | 128 KB of passes | 18.0 | 4.5 | 2.4 |
| 4 | 1 KB pass | 24.7 | 9.6 | 0.0 |
| 4 | 128 KB of passes | 26.4 | 9.5 | 4.7 |
| 8 | 1 KB pass | 46.0 | 19.8 | 0.1 |
| 8 | 128 KB of passes | 52.3 | 21.0 | 8.8 |

The fixed cost of a split falls from about 6 to 7 us a band to about 2.5 us. Splitting still only pays for bands of
real work: `d3dx-tex` splits a level only from 512 DXT blocks (256 a thread), where a band is tens of microseconds or
more. The gain in play (stutter frames on the streaming save, nv-rs#254's measure) is the consumers' to show.
