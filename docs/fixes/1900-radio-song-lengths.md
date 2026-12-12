### Radio song lengths

From Psycho's radio fix (`psycho-engine-fixes/src/mods/perf/radio/music.rs` and
`docs/radio_scan_hitch_evidence.md` in its repository), built from the exe; two of its parts.

- **The duration left on a channel.** Music plays on two channels that cross-fade (`FalloutAudioMedia`).
  Opening a file (`008300c0`) sets up the next channel and wakes its thread, which publishes the file's
  position and duration (`011dd320` for channel A, `011dd354` for B) once it runs. Until then the channel
  holds what its last file published: a channel is cleared only when its file's thread ends, after its
  fade-out. A radio station asks for the duration right after opening the song (`008308c0`) and keeps a
  positive answer as the song's length, which decides when it moves to the next song. A song opened while
  the channel's last song still faded out (a quick change of station) got that song's length: cut short,
  or followed by silence. With the row the opened channel's duration is cleared under the lock before its
  thread is woken, so the station gets 0 and asks again later, as it does for any song whose thread has
  not answered yet. The clear alone leaves a window: each channel has one thread, and the last song's
  thread, still fading out, runs on until the end of its round (up to one update, at most 100 ms), where
  it sees the new ID and stops. That round first writes its own length to the channel again, and the new
  song's thread starts only after it, so a station asking meanwhile still got the old length. So the row
  also takes Psycho's check at the four places the thread writes the duration (its start-up and each
  round, for either channel: `00830c97`, `00830d2c`, `0083135d`, `008313d7`): the write happens only while
  the channel's ID is still the thread's, under the same lock as the open. The duration then stays 0 from
  the open until the new song's own thread publishes its length. Psycho also ties the station's progress
  to the songs' ends; that part is not taken.
- **The sync loop.** Each round the music thread (`00830b30`, the loop at `00831790`) brings the time since
  the channel's synch start into the file's length by taking the length off while it is longer, then seeks
  when the position is off by more than the tolerance. With a length of 0 (none known: the thread's first
  rounds, or a failed duration query) that loop never ends: the music stops and the thread spins on one
  core for good. With a clock behind the synch start the time wraps to about four billion milliseconds,
  taken down one length at a time before the clamp to 0. With the row a length of 0 with time to bring in
  skips the seek (playback goes on where it is, as Psycho does), and otherwise the time is
  `(time - 1) % length + 1`, the loop's own answer, in one step. Where the loop ends the row's answer is
  the loop's.

The media object's open (`00830010`) and the channel thread (`0082f7b0`) call the two by address now, so the
row applies there too. Tested: `falloutaudiomedia.rs`'s `the_radio_open_clears_the_duration_before_waking_the_thread`
(the duration the thread sees when woken: the last file's without the row, 0 with it; the other channel
keeps its own), `a_fading_thread_no_longer_writes_its_length_over_the_next_song` (a song opened on a
channel while its last song's thread runs one more round: with the original's thread proc that round
writes the old 10 s back and the station gets it; with the row's the station gets 0 until the new song's
thread publishes its own 20 s), `bring_into_length_is_the_loops_answer` (against the loop for lengths 1 to 2^31-1),
`the_bounded_sync_plays_as_the_original_within_the_length` (the same calls as the original's thread
proc on the play test) and `the_bounded_sync_skips_the_seek_without_a_length` (a length of 0 ends the
run with no seek, where the original's never ends).

