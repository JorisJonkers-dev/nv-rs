### The sequence activation wrappers answer what they call
- Files: `crates/engine-fallout-forms/src/units/fallout_shared/bgsopencloseform.rs` (`fn_0047aab0`, `fn_0047b220` and their `funcs` rows)
- Upstream approach: the translations of `0047aab0` (`NiControllerManager::ActivateSequence` in kNVSE's headers) and `0047b220` (`DeactivateSequence`) return nothing, so a caller that reads the answer reads 0
- Fork approach: both answer their callee's `eax` (`00a34f20`'s, and the slot `+0x8c`'s): the exe does nothing after the call but restore the frame and return, so `eax` still holds that answer
- Decision: keep; offer upstream (a translation fix)
- Reason: kNVSE's `ActivateAnim` and `DeactivateAnim` answer the `bool` these return; in the game run (nv-rs#1329) both answered 0 on the player, also when the sequence played
- Evidence: `bgsopencloseform::physics_work_ahead_tests::at_0047b220_answers_what_the_slot_answers`, `at_0047aab0_answers_what_the_sequence_activation_answers`
