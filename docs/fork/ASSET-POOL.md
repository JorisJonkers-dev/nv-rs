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
| Texture levels (`d3dx-tex`, the mip filter's and the resampler's bands) | a `std::thread::scope` per level, a thread started per band | `Pool::bands`, at most as many helpers as the pool has workers (`d3dx-tex` `fork_bands.rs`) | done |
| Sound decode ahead (`engine-platform` `vorbisfile.rs`, `fork_vorbis_pool.rs`) | a host thread started per opened sound (`nv-vorbis-ahead`) | pool jobs of 256 KB of samples, one per sound at a time; parked (no job, no worker) 16 MB ahead, as the thread waited | done |
| Archive reads (`engine-platform` `files.rs`) | the game's `ReadFile` on the archive, on the calling game thread, with the kernel lock given back | the queued tasks' reads made ahead on the pool (`fork_read_ahead.rs`), off unless `NV_ARCHIVE_READ_AHEAD`; the game's own read unchanged | built, not measured |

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

### Texture levels

`cargo run --release -p d3dx-tex --example fork_pool_textures`, with `NV_ASSET_POOL` unset and `=off` alternated:
the two synthetic 1920x1080 files (DXT5, A8R8G8B8; one level each, resampled to 2048x2048, the chain made by the box
filter), one thread making them, best of seven. Same machine; the load average was 25 to 57 on 16 cores from other
builds.

| Run | Pool (12 workers) | Off (scoped threads) |
| --- | ---: | ---: |
| 1 | 206.6 ms | 245.7 ms |
| 2 | 226.8 ms | 217.1 ms |

The texture hashes are the same both ways (`b821522e3a84b112`). The times are inside the run-to-run spread: a
2048x2048 texture starts about 60 band threads, about 0.4 ms of a 100 ms texture, so the pool's gain here is that the
loading threads no longer start threads of their own and share a bounded set of workers, not speed on one texture.
Before the helpers were capped at the pool's workers, a level of 16 bands on 13 runners took two rounds of bands and
was slower than scoped threads; the cap removes that. A measurement in play (stutter frames on the streaming save,
nv-rs#254) needs the Linux bench (docs/fork/BENCH.md: its guard, scope and nested window are Linux-only).

### Sounds

Identity: `vorbisfile::fork_pool::tests` compare every `ov_read` answer of the pool against the thread worker (a short
sound, one far past the 16 MB limit that parks and resumes, odd read lengths); vorbisfile's own decode-ahead tests run
on the pool, the default. Not measured here: the game's own `.ogg` files are in its archives, and the test that decodes
them ahead against the decoder (`the_games_files_decode_ahead_to_the_same_bytes`) needs a folder of them
(`NV_VORBIS_TEST_DIR`); the gain in play needs the game running on the Linux bench.

### Archive reads made ahead

The game reads an archive one asset at a time (a seek to the file's record, one read of its whole stored size), in the
order its loading threads take queued tasks (`IOManager`), and `files.rs` already reads with the kernel lock given back.
What the next read will be is known only in the game's own queue. The loader's queue seam (LOADER-JOBS.md,
`loader_jobs::task_queued`, `task_read`, `archive_path`, `set_on_queued`) gives it: each file task's archive record,
with offset and size, as `00c3fb50` puts the task in the loader's map, before the loading thread is signalled. A
snapshot of the map at each `UpdateQueue` (`queued_reads`) found none in the game (nv-rs#1351): the one loading thread
takes a task as soon as it is signalled and main drains the rest itself (`LoadQueuedPriority`) before its next
`UpdateQueue`.

`engine-platform` `fork_read_ahead.rs` is the consumer, off unless `NV_ARCHIVE_READ_AHEAD` is `on` (or `1`, `auto`,
`true`, `yes`); it also needs the pool (`NV_ASSET_POOL` not off). As each task is queued, the queuing thread finds the
archive's file on this system once (the path `files.rs` opens) and hands every read not handed on before to the pool as an `Ahead` job. The job reads the bytes through its own handle
and drops them, so the loading thread's own read, unchanged, finds them in the operating system's file cache. Bounds:
a read over 32 MB is left to the game, at most 128 MB are in flight, the last 8,192 reads are remembered so a record
queued again is not read twice. A read gains only when several tasks are queued before the loading thread reaches
them (a cell's load); whether it does is measured in game (#1329). Nothing waits for a job; a job that runs late costs one more read from the cache.

The log gets one line at start ("archive read-ahead: on, ...") and a counters line every 4,096 reads and at the end of
the run: snapshots and main's time in them, reads seen, handed on, read (MB and the workers' time), failed, and those
left out (handed on before, too big, over the bytes in flight, without a file). To measure: one load (a new game, a
save's load, a fast travel) with the setting unset and with it `on`, each from a cold file cache (Linux:
`echo 3 > /proc/sys/vm/drop_caches`; macOS: `purge`), the hitch log's load lines against each other and the counters
line for the read-ahead's share. On a warm cache a read is a copy of microseconds and no gain is expected. Not measured
yet: the check is owed in game (issue #1329).
