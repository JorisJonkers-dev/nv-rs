### SetWeaponRegenRate result
- Files: `crates/nvse/src/commands/weapons.rs` (`set_regen_rate`, out of the `float_setters!` list)
- Upstream approach: `SetWeaponRegenRate` is one of the float setters, which leave the result at 0
- Fork approach: it sets the rate and answers 1 when the form is a weapon, 0 otherwise
- Decision: keep; offer upstream, drop when upstream answers 1
- Reason: xNVSE 6.4.9 `Commands_Inventory.cpp` `Cmd_SetWeaponRegenRate_Execute` sets `*result = 1` after writing `regenRate` (the other float setters do not), so a script reading the answer saw 0 where xNVSE gives 1
- Evidence: `crates/nvse/src/commands/fork_tests/forms_tests.rs::regen_rate_setter_answers_one_for_a_weapon_and_zero_otherwise`
