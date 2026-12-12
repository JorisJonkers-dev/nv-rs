//! Fork: the load order's two hard limits stop the run with a message, where the shipped game says
//! nothing and crashes later (nv-rs#1253, nv-rs#608; docs/MODS.md, "Which plugins load").
//!
//! The data handler's load (`fn_00463070`) reports a missing master and a 256th file through
//! `Error` (`0040fbe0`), which is empty in the shipped exe: with a missing master it answers false
//! and the start goes on to a null read at frame 0; with more than 255 files the 256th takes
//! compile index 0xFF (the created forms' index) and writes past the 255 slots of `pFileIndex`.
//! Here both stop the run instead, naming the plugin, the master or the count, so a launcher can
//! show the reason. `NV_LOAD_ORDER_CHECKS=off` (or `0`) keeps the shipped behaviour.

use std::sync::OnceLock;

/// The most files a load order holds: compile indexes 0 to 0xFE (0xFF is the created forms').
pub const MOST_FILES: u32 = 255;

/// `NV_LOAD_ORDER_CHECKS`: on unless `off`, `0`, `no` or `false`.
pub fn setting(value: Option<&str>) -> bool {
    !matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("off" | "0" | "no" | "false")
    )
}

/// Whether this run stops on a broken load order ([`setting`] of the environment, read once).
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.with(|t| t.get()) {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| setting(std::env::var("NV_LOAD_ORDER_CHECKS").ok().as_deref()))
}

#[cfg(test)]
thread_local! {
    static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with the checks `on` on this thread (tests of the shipped behaviour).
#[cfg(test)]
pub fn with_checks<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let before = TEST_ON.with(|t| t.replace(Some(on)));
    let result = f();
    TEST_ON.with(|t| t.set(before));
    result
}

/// The stop for `plugin`, whose master `master` (`None`: the file names none) is not loaded.
pub fn missing_master_text(plugin: &str, master: Option<&str>) -> String {
    let master = master.unwrap_or("<unknown>");
    format!(
        "load order: {plugin} needs the master file {master}, which is not in Data or not \
         loadable: install or activate {master}, or deactivate {plugin} \
         (NV_LOAD_ORDER_CHECKS=off goes on as the game does, to a crash)"
    )
}

/// The stop for `count` selected plugins, over [`MOST_FILES`].
pub fn too_many_text(count: u32) -> String {
    format!(
        "load order: {count} plugins are selected, and the game holds at most {MOST_FILES} \
         (a form id has one byte for its plugin): deactivate {} or merge plugins \
         (NV_LOAD_ORDER_CHECKS=off goes on as the game does, with form ids of different \
         plugins mixed)",
        count - MOST_FILES
    )
}

/// Stops the run with `text`.
pub fn stop(text: &str) -> ! {
    panic!("{text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checks_are_on_unless_switched_off() {
        assert!(setting(None));
        assert!(setting(Some("on")));
        assert!(setting(Some("1")));
        for off in ["off", "0", "no", "false", " OFF "] {
            assert!(!setting(Some(off)), "{off}");
        }
    }

    #[test]
    fn the_texts_name_the_plugin_the_master_and_the_count() {
        let text = missing_master_text("Mod.esp", Some("Needed.esm"));
        assert!(
            text.contains("Mod.esp needs the master file Needed.esm"),
            "{text}"
        );
        assert!(missing_master_text("Mod.esp", None).contains("<unknown>"));
        let text = too_many_text(258);
        assert!(text.contains("258 plugins"), "{text}");
        assert!(text.contains("at most 255"), "{text}");
        assert!(text.contains("deactivate 3"), "{text}");
    }
}
