// SPDX-License-Identifier: GPL-3.0-only
//! Functions to run on the engine before the game's code starts (the fork's seam): `Host::start_with` runs the game up to
//! main's first frame, and what the game does on the way (building the main menu, for one) can only be replaced by a
//! registration made before that. A caller (the scene run, docs/fork/SCENE.md) adds its functions with [`add`] before the
//! start; the host runs them once, in order, at the start ([`run`]).

use engine::Engine;
use std::sync::Mutex;

type Hook = Box<dyn FnOnce(&mut Engine) + Send>;

static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());

/// Adds a function to run before the game starts.
pub fn add(hook: impl FnOnce(&mut Engine) + Send + 'static) {
    HOOKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(Box::new(hook));
}

/// The plugin INI files' lines (`nvse::plugin_ini`, #508) in the host's log: its text file and JSON lines, not only
/// stderr.
fn plugin_ini_line(line: &str) {
    fork_log::info!(target: "host", "{line}");
}

/// Runs and forgets every added function (the host, before the game's first frame), after pointing the extenders'
/// plugin INI lines at the host's log (before the extenders are installed, which read their files) and giving the
/// archive report the official plugins' names.
pub fn run(engine: &mut Engine) {
    nvse::plugin_ini::set_sink(plugin_ini_line);
    // The archive report names the official add-on packs' archives by their plugin.
    engine_fallout_forms::fork_archive_report::set_official_plugins(
        &esm::load_order::OFFICIAL_FILES,
    );
    let hooks = std::mem::take(&mut *HOOKS.lock().unwrap_or_else(|p| p.into_inner()));
    for hook in hooks {
        hook(engine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_functions_run_once_in_order() {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        for n in 1..=2 {
            let log = log.clone();
            add(move |_| log.lock().unwrap().push(n));
        }
        let mut e = Engine::new();
        run(&mut e);
        run(&mut e);
        assert_eq!(*log.lock().unwrap(), vec![1, 2]);
    }
}
