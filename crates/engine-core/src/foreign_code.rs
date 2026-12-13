// SPDX-License-Identifier: GPL-3.0-only
//! Calls from translated game code into code that is not the game's: a plugin DLL's function
//! whose address a plugin wrote into a game vtable or function pointer (#1361, ADR-0018). Such a
//! call reaches [`Engine::call`] with an address no translation is registered at; before the
//! engine stops it as an untranslated function, it asks the entry installed here (the plugin
//! host's: an address inside a mapped plugin image runs in its x86 interpreter). `None` from the
//! entry, or no entry, keeps today's stop.
//!
//! The call arrives in the engine's uniform form (argument words in order, `this` first), which
//! does not say the convention; the entry decides how to lay the words out for the guest.

use crate::{Engine, Ret};

/// The entry: the engine, the address called, the argument words; `Some` is the call's answer.
pub type Entry = fn(&mut Engine, u32, &[u32]) -> Option<Ret>;

static ENTRY: std::sync::OnceLock<Entry> = std::sync::OnceLock::new();

/// Installs the entry (the first call wins: one plugin host a program).
pub fn install(entry: Entry) {
    let _ = ENTRY.set(entry);
}

/// The installed entry's answer for a call to `addr`, `None` when there is none or it declines.
pub(crate) fn enter(e: &mut Engine, addr: u32, args: &[u32]) -> Option<Ret> {
    ENTRY.get().and_then(|f| f(e, addr, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUGIN_CODE: u32 = 0x2019_a020;

    fn plugin(_: &mut Engine, addr: u32, args: &[u32]) -> Option<Ret> {
        (addr == PLUGIN_CODE).then(|| Ret {
            eax: args.iter().sum(),
            ..Ret::default()
        })
    }

    /// A call to an address with no translation goes to the installed entry first; an address
    /// the entry declines still stops as an untranslated function.
    #[test]
    fn an_untranslated_address_goes_to_the_entry_before_the_stop() {
        install(plugin);
        let mut e = Engine::new();
        assert_eq!(e.call(PLUGIN_CODE, &[1, 2, 3]).eax, 6);
        let stop = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Engine::new().call(0x0012_3450, &[]);
        }));
        let why = stop.expect_err("stops");
        let text = why.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(text.contains("not translated yet"), "{text}");
    }
}
