### Direct file access

Mod Limit Fix 7 and Cell Offset Generator 1.08 (WallSoGB, GPL-3.0; Viva New Vegas and TTW's guide install
both) change how the game reaches its files, and JohnnyGuitar NVSE (LGPL-2.1, in both guides) lets its
archives' files lie anywhere in an archive of up to 4 GB (its `bFullOffsetRange`, on by default, which
needs Mod Limit Fix). The row does the same, built from the exe (`crates/host/src/direct_files.rs`).

- **The original.** `NiFile` and its subclass `BSFile`, which read every plugin, archive and loose file,
  keep a C runtime `FILE` and reach it through Obsidian's "Serialized IO Thread": each read, write and
  seek is queued to that one thread, which runs `fread`, `fwrite` or `fseek` and then wakes the caller.
  The C runtime holds at most 512 open files, and the game keeps one on each plugin for each of its
  form-loading threads: about 140 plugins fill it (Mod Limit Fix's author). Its `fseek` takes a signed
  32-bit offset and its `ftell` refuses a position past 2 GB, so a file larger than 2 GB can't be read
  past that point, and its size reads as 0. And an archive keeps each file's offset in 31 bits: the
  32nd is a mark the PC game never sets (the check that a file has data compares it with the archive's
  headers-only bit), so a file stored at 2 GB or more in an archive has no data. Generated object LOD
  textures are "often exceeding 2GB, especially with Tale of Two Wastelands" (VNV's LOD guide), and
  packed into one archive: in the original, every texture stored past 2 GB is missing.
- **The row.** `NiFile`'s and `BSFile`'s opens (`00aa14d0`, `00aff300`) open the file with the platform's
  `CreateFileA` as the C runtime's `fopen` of the same mode does (the same access and creation), and keep
  the handle, marked by its low bit, where the `FILE` was. The IO thread's three calls (`00aa85c0`,
  `00aa8610`, `00aa8660`) read, write and seek it on the calling thread with `ReadFile`, `WriteFile` and
  `SetFilePointer`; `NiFile`'s seek (`00aa16d0`) moves it with 64-bit positions; the sizes (`00aa15f0`,
  `00b004e0`) come from `GetFileSizeEx`; `fclose` (`00ec9907`) closes it. The IO thread is not started
  (`00aa7eb0`) and its stop at the end has nothing to stop (`00aa81d0`); nothing else in the exe waits on
  it. A `BSFile` in text mode (the game's own dumps) and a `FILE` handed to one keep the C runtime, whose
  calls now run on the calling thread too. The archive functions that read a file's offset word take all
  32 bits of it, at JohnnyGuitar's sites: the check that a file has data (`00afb2a0`), the making of a
  file's object by its indices and by its entry (`00afa550`, `00afa750`), the invalidations of a file
  that is loose on disk (`00afb190`, `00afac20`, `00afac90`, `00afad00`: they clear the whole word, since
  an offset of 0 is what marks a file with no data), and the readers for a log line, a queued file's
  description and its place in the loading queue (`0043c3b0`, `00c3d0e0`, `00c3d440`). An archive's read
  (`00afb7a0`) moves its file by the difference of two 32-bit positions, a relative seek: the row's seek
  lands such a move where the game's 32-bit sum puts it, so every position of an archive of up to 4 GB is
  reached (JohnnyGuitar instead splits the move at `00afb99b` into steps that Mod Limit Fix's signed seek
  can take).
- **What differs from the original.** No limit on open files. A read, write or seek runs on the thread
  that asks instead of waiting for the IO thread's turn (with real threads the platform's file calls
  still run one at a time, under its lock, and an archive keeps its own lock around each seek and read,
  as in the original). A seek from the start reads the game's 32-bit position as unsigned, so positions
  and sizes up to 4 GB work; past 2 GB the original refused the seek and gave the size as 0 (a file of
  4 GB or more still answers 0). A relative seek of 2 GB or more, on or back, goes where the game's 32-bit
  sum points (the original's `fseek` refused it or went astray). A move before the start is still refused
  in a file under 2 GB, where its sum is always past the end; in a file of 2 GB or more it lands at the
  sum even past the end, as a move on past the end does, so an archive's bad entry reads nothing instead of
  leaving the whole archive unreadable. An archive's files stored at 2 GB or more are found and read;
  in an archive under 2 GB nothing changes (no offset there sets bit 31). The C runtime's undefined cases
  answer as Windows does, as with Mod Limit Fix: a read of a file opened only for writing answers 0 (the
  C runtime answered 0, or copied bytes out of its own write buffer), and a write right after a read
  through one file opened for update is written (the C runtime dropped it, or refused it).
- **Not taken from Mod Limit Fix.** Its opens differ from the C runtime's in the write modes (`"wb"`
  opened without emptying the file, `"ab"` failing on a missing file), it reads every seek offset as
  signed, and it opens text-mode files in binary. The row keeps each mode's meaning, and text mode on the
  C runtime.
- **Tested** (`direct_files.rs`; the archive functions also in `engine-bs`'s `archive.rs` and
  `queuedfiles.rs`, registered from the one list the row registers, `archive::full_offset_range`, and
  called at their addresses): the same answers, bytes, positions and files as the C runtime's path for reading (31
  steps: through, around, inside and outside the buffer, at and past the end, a refused seek), for
  `NiFile`'s two write modes and for `BSFile`'s three binary modes, a missing file in each (and only the
  file's own handle left open), and its size asked before any open in each binary mode; 600 files held
  open at once and each read while all 512 of the C runtime's are taken, where the original's open fails;
  a 3 GB sparse scratch file read at 2.25 GB and at its end, reached from the start, the position and the
  end, with its size (the original: the seek refused, the size 0), and relative seeks of 2 GB and more
  on and back reaching their markers, and one before the start whose sum is past the end landing there,
  the file still good; a 5 GB sparse file answering size 0, as the original does past 2 GB; a 2.5 GB
  sparse archive with files below, across and past 2 GB, made by `00afa550` (the original makes none for
  the one past 2 GB) and read by `00afb7a0` in an order that moves its file back and on by more than 2 GB;
  an entry past such an archive's end, read after one near its start: nothing read, and the archive still
  good for the next file; the archive functions on a file at
  `0x80000300`: data, a file object starting there, the lookup finding it, and each invalidation clearing
  the whole word; the IO thread not started, and its calls answered at once.
- **Measured** (2026-11-11, the short route, real threads, Vulkan, the play profile; a warm-up run, then the
  row off, on, on, off, on a machine busy with builds): the Goodsprings `coc` load took 3.0 and 3.1 s with
  the row and 4.0 to 5.7 s without it (every run without it, the warm-up included); the save's load from
  the menu 3.7 and 4.4 s against 4.1 to 7.4 s. The route check passed in all five
  (`measure/vnv-batch1/host-file-io/runs/c1`).

