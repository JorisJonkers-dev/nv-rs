### Causes keep no witness lists

lStewieAl's ActorCause Save Bloat Fix (`ActorCauseSaveBloatFix.dll`, read in its disassembly), built from
the exe. An `ActorCause` (Xbox PDB; 0x1c bytes) is made for each projectile, explosion and other thing an
actor causes (`0066e010`): its actor, a list at +4 (`pWitnesses`, Xbox PDB), its origin, an id. The
constructor fills the list with what the actor's process answers at its slot +0xf4: a copy of the
actor's detection states, one 0x24-byte record per actor it detects. Every cause on the game's cause list
is saved (`0066e390`): each record as a form id and eight values with their spacers, 42 bytes (40 before
the save's form version 8). The plugin skips the copy (a jump at `0066e099`), skips the save's loop
(`0066e3de`) and, on load, reads the count and skips its records by their size (`0066e499`).

The row: the constructor (`0066e010`) asks for the actor's process as before but does not call its slot
+0xf4, so the list stays empty, as it is for a cause of an actor without a full process in the original
too; the load (`0066e440`) reads each saved record with the original's reader (`008d7140`) into a record
on the stack and drops it, so a save written by the original or by vanilla is read to the same byte
(spacers and the version's extra byte included) and keeps no list. The save itself is left as it is: with
no list made or loaded it writes a count of 0, the same bytes the plugin writes. Who reads the list:
only the cause's own functions (`0066df40` frees it, `0066e100` removes an actor's record, `0066e200`
resets it, `0066e390`/`0066e440` save and load it, `0066e640` resolves its form ids after a load); the
Xbox PDB has no accessor for it. So what a player sees is smaller saves that save and load faster in long
fights (the guides quote 15-30%; not measured in nv-rs). A save made with the row loads in vanilla and in
the original (count 0), and one made without it loads with the row.

Tested: `run_0066e010.rs`'s `without_witnesses_the_process_is_asked_but_nothing_is_copied` (the same words
as the original's except +4, and the process's slot never called) and `actorcause.rs`'s
`load_game_without_witnesses_reads_each_record_and_keeps_none` (three records read by `008d7140`, nothing
allocated, no list) and `the_list_loads_each_cause_by_address`.

