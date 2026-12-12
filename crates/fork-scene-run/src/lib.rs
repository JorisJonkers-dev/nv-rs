// SPDX-License-Identifier: GPL-3.0-only
//! The engine's side of a scene run (nv-rs#479): between two of main's frames the runner sends the
//! player to each place of the request the game's own way and says when it has arrived. The state
//! machine ([`Runner`]) is pure and tested without a game; [`EngineWorld`] is the one piece that
//! calls the game's functions.

mod hook;
mod script;
mod view;
mod world;

pub use hook::{exit_status, install};
pub use world::EngineWorld;

use fork_scene::routes::{Route, RouteEnd, RouteRow};
use fork_scene::{Place, Request};

/// What main's frame shows (the viewer maps `host::uncap::Screen` to this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Play,
    Menu,
    Loading,
}

/// What the runner needs of the game; [`EngineWorld`] is the real one.
pub trait World {
    fn screen(&self) -> Screen;
    /// Sends the player to the place through the game's own exterior placement.
    fn go_to(&mut self, place: &Place) -> Result<Target, String>;
    /// The player's position and the grid cell of its parent cell's coordinates, when it has a cell.
    fn player(&self) -> Option<Standing>;
    /// The id of the top menu (`Interface::GetTopMenuID`), 0 for none.
    fn top_menu(&mut self) -> u32 {
        0
    }
    /// Holds the world still (idempotent, called every frame once the player has been sent): the
    /// game hour and a stopped clock, the weather, the interface hidden, and no AI processing unless `ai`
    /// (a bench: the people and creatures are processed as well as drawn).
    fn freeze(&mut self, _hour: f32, _weather: u32, _ai: bool) {}
    /// The form id of the weather `name` (an editor id or a form id in hex).
    fn weather_form(&mut self, name: &str) -> Result<u32, String> {
        u32::from_str_radix(name.trim_start_matches("0x"), 16)
            .map_err(|_| format!("scene: no weather `{name}` (a form id in hex)"))
    }
    /// Hides the 3D of every actor but the player in the cells around the player (`NiAVObject`
    /// culled flag); the number hidden now.
    fn hide_actors(&mut self) -> u32 {
        0
    }
    /// Sets the float game setting `name` (the game's own settings collection, looked up by name);
    /// `Ok(false)` while the collection does not exist yet, an error for a name or type it does not know.
    fn set_float_setting(&mut self, _name: &str, _value: f32) -> Result<bool, String> {
        Ok(true)
    }
    /// The interior cell the last `go_to` sent the player into (an opaque id), 0 for an exterior place.
    fn target_cell(&self) -> u32 {
        0
    }
    /// The player's parent cell (the same id), 0 when it has none.
    fn player_cell(&self) -> u32 {
        0
    }
    /// Moves the player to `pos` (the console's `setpos`: the game's own position setters, one frame's step of a walk
    /// along a place's `path`); the world then streams the cells around it as it does for a walking player.
    fn move_player(&mut self, _pos: [f64; 3]) -> Result<(), String> {
        Err("this world cannot move the player".into())
    }
    /// Turns the player to face `heading` degrees (the console's `setangle Z`), where it stands.
    fn turn_player(&mut self, _heading: f64) -> Result<(), String> {
        Err("this world cannot turn the player".into())
    }
    /// Sets the whole-number game setting `name`; `Ok(false)` while the settings do not exist yet, an error for a name or
    /// type it does not know.
    fn set_int_setting(&mut self, _name: &str, _value: i32) -> Result<bool, String> {
        Ok(true)
    }
    /// Closes the message box on top (`MessageMenu::ClearMessageQueueHead`); false when the top
    /// menu is not a message box.
    fn dismiss_message(&mut self) -> bool {
        false
    }
    /// Holds the world still (the game's own flag of the free camera's frozen world: the sky, the calendar and the
    /// animations do not advance) or lets it run. The first place of a start without the main menu waits for its
    /// send with the world held, as the menu's own menu mode held it: so the frames before the send change nothing.
    fn hold_world(&mut self, _on: bool) {}
    /// Sets the time that drives the trees' and brush's sway to a fixed value (once, as the place is reached): the
    /// accumulator the tree update adds each frame's time to. Without it the phase of the sway at the picture depends
    /// on how many loading-screen frames the move took, which varies by one between runs (nv-rs#484).
    fn pin_sway_time(&mut self) {}
    /// Puts the free camera where the place says (the console's `tfc` without the console: the game's own
    /// fly camera, the player not simulated, nothing falls or reacts) and aims it; `standing` is where the
    /// player stands. Idempotent: called again every frame until the picture. Returns where the camera is
    /// and its heading and pitch.
    fn camera(&mut self, _place: &Place, _standing: [f64; 3]) -> Result<Target, String> {
        Err("this world has no free camera".into())
    }
    /// Whether the plugin `name` (a file name such as `OldWorldBlues.esm`, any case) is in the game's loaded files;
    /// `None` while the game has not loaded its data yet.
    fn plugin_loaded(&mut self, _name: &str) -> Option<bool> {
        Some(true)
    }
    /// Asks the drawing layer to write the next present's frame as a BMP at `path`.
    /// The loaded square of cells around the player, in one line, for the log (nothing for a fake).
    fn loaded_cells(&mut self) -> Option<String> {
        None
    }
    fn ask_picture(&mut self, path: &std::path::Path);
    /// The plugin file names of the game's load order, in order; `None` while the game has not loaded its files.
    fn load_order(&mut self) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    /// One leg of a route planned by the game's own pathing (the search NPCs use), in the world space `world`: from
    /// `from` (`None`: where the player stands) to `to`.
    fn find_path(&mut self, _world: &str, _from: Option<&RouteEnd>, _to: &RouteEnd) -> PathAnswer {
        PathAnswer::NoPath("this world has no pathing".into())
    }
    /// Shows the navmesh and draws `points` as temporary debug lines (a debug aid, `NV_SCENE_ROUTE_DRAW=1`).
    fn draw_route(&mut self, _points: &[[f64; 3]]) {}
    /// Runs the place's script `lines` as the console runs a line, on the reference `on` (editor id or form id in
    /// hex; `None`: the player): the log lines (each line's outcome and what it printed on the console).
    fn run_script(&mut self, _lines: &[String], _on: Option<&str>) -> Vec<String> {
        vec!["script lines are run only in the game".into()]
    }
}

/// What the game's pathing answered for one leg of a route.
#[derive(Clone, Debug, PartialEq)]
pub enum PathAnswer {
    /// The path's nodes, from the start to the end.
    Found(Vec<[f64; 3]>),
    /// Not answered yet (the navmesh around an end is not loaded, or the path ends where the loaded navmesh does):
    /// asked again a little later, until [`BAKE_TRIES`] tries have been made.
    NotYet(String),
    /// There is no path (or an end does not exist): the place is skipped.
    NoPath(String),
}

/// How often a route's planning is tried before it counts as timed out, and the frames between two tries.
pub const BAKE_TRIES: u32 = 12;
pub const BAKE_RETRY_FRAMES: u32 = 10;

/// Where a place turned out to be: a place by reference is resolved by the game's data when it is sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub pos: [f64; 3],
    pub heading: f64,
    pub pitch: f64,
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub pos: [f64; 3],
}

/// What the viewer's loop does next.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Run the next frame.
    Continue,
    /// The place was reached and the world is ready (logged): its name and where the player stands;
    /// with a picture asked for, the PNG's path.
    Reached {
        place: String,
        pos: [f64; 3],
        picture: Option<std::path::PathBuf>,
    },
    /// Every place has been reached.
    Finished,
    /// A condition failed: the one plain line the run ends with.
    Failed(String),
}

/// The frame count `NV_REPEATABLE` is given (the run ends before it, at its last place).
const REPEATABLE_FRAMES: &str = "100000000";

/// The game setting that starts the idle camera, and the seconds it is set to.
pub const VANITY_SETTING: &str = "fVanityModeAutoDelay";
pub const VANITY_OFF_SECONDS: f32 = 1_000_000.0;

/// The settings that give the player experience for finding a place: set to 0 in a frozen world. Each far move onto a map
/// marker's land is a discovery; a score of them in one start earned a level, whose menu (`LevelUpMenu`, class `0x403`) then
/// stood over the world and ended the soak (the sweep, nv-rs#479).
pub const XP_SETTINGS: [&str; 2] = ["iXPRewardDiscoverMapMarker", "iXPRewardDiscoverSecretArea"];

/// Frames the free camera is held before the picture (or the soak) of a place that has one.
pub const CAMERA_FRAMES: u32 = 30;

/// How far (game units) the player's height may move from where the count started and still be standing.
pub const STAND_TOLERANCE: f64 = 0.25;

/// The exit status of a scene run that failed (the table in docs/fork/PLAY-MODE.md).
pub const EXIT_SCENE_FAILED: i32 = 70;

#[derive(Debug, PartialEq)]
enum Phase {
    /// Waiting for the main menu to be up so the game can be sent from it.
    WaitMenu,
    /// `go_to` was called at this time (seconds); waiting for the player to stand in the cell.
    Going {
        since: f64,
    },
    /// In the place's cell: ready once the player has stood still for `settle_frames` frames.
    Settling {
        since: f64,
        last_z: f64,
        stable: u32,
    },
    /// Running `left` more frames at the place, timing each (`last` is the clock at the frame before).
    Soaking {
        since: f64,
        left: u32,
        last: f64,
        pos: [f64; 3],
    },
    /// The player stands; the free camera is held in place for `left` more frames so the world has drawn
    /// from there (terrain and objects around the camera load on its first frames).
    Camera {
        since: f64,
        left: u32,
        pos: [f64; 3],
    },
    /// Ready; the picture is asked for when `place_frames` reaches `until` (a fixed frame after the send).
    Holding {
        since: f64,
        until: u64,
        pos: [f64; 3],
    },
    /// The player stands at a place with a route to plan: the game's pathing is asked every [`BAKE_RETRY_FRAMES`]
    /// frames, `tries` made so far, `wait` frames to the next.
    Baking {
        since: f64,
        pos: [f64; 3],
        tries: u32,
        wait: u32,
    },
    /// The picture was asked for; waiting for the frame's file.
    Waiting {
        since: f64,
        bmp: std::path::PathBuf,
        pos: [f64; 3],
    },
    Done,
}

/// Average, 99th percentile and largest of the frame times (milliseconds); sorts `ms`.
fn frame_stats(ms: &mut [f64]) -> (f64, f64, f64) {
    if ms.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg = ms.iter().sum::<f64>() / ms.len() as f64;
    let p99 = ms[((ms.len() - 1) as f64 * 0.99).round() as usize];
    (avg, p99, ms[ms.len() - 1])
}

/// One frame of a look: the heading, and the position while walking.
fn look_frame(w: &mut dyn World, heading: f64, at: [f64; 3], what: &str) -> Result<(), String> {
    w.turn_player(heading)?;
    if what.starts_with("walking") {
        w.move_player(at)?;
    }
    Ok(())
}

/// Plans every leg of `route` with the world's pathing and joins them; the first leg that is not found decides the answer.
fn bake(w: &mut dyn World, route: &Route) -> PathAnswer {
    let mut legs = Vec::new();
    for (from, to) in route.legs() {
        match w.find_path(&route.world, from, to) {
            PathAnswer::Found(points) if points.len() >= 2 => legs.push(points),
            PathAnswer::Found(_) => {
                return PathAnswer::NoPath(format!(
                    "the path to {} has fewer than two nodes",
                    to.describe()
                ))
            }
            other => return other,
        }
    }
    PathAnswer::Found(fork_scene::routes::join_legs(legs))
}

/// Frames of `sorted` (frame times in ms, sorted) that are hitches: at least 8 ms and at least twice the median frame,
/// the rule of the engine's hitch log.
fn hitch_frames(sorted: &[f64]) -> usize {
    let Some(median) = sorted.get(sorted.len() / 2) else {
        return 0;
    };
    let floor = (median * 2.0).max(8.0);
    sorted.iter().filter(|m| **m >= floor).count()
}

/// Visits the request's places in order.
pub struct Runner {
    request: Request,
    next: usize,
    phase: Phase,
    /// Frames the screen has shown the menu (or play, for a later place) since the last send.
    steady: u32,
    /// Where the place being visited resolved to.
    target: [f64; 3],
    /// The frame times (ms) of the soak in progress.
    ms: Vec<f64>,
    /// `NV_SCENE_TRACE=1`.
    trace: bool,
    /// With the trace: the previous frame's player position (bits), and after a send the position it left and the frames
    /// still to scan for words that hold it (nv-rs#474, #486: who writes the old position back).
    prev_bits: [u32; 3],
    scan: Option<([u32; 3], u32)>,
    just_sent: bool,
    /// The place was sent in this frame: the clock of the way there starts at the next step, not at the frame that
    /// sent it, since sending can hold the main thread for long (a movie, a load) and that is not time on the way.
    restart_clock: bool,
    /// The idle camera's setting is set.
    vanity_off: bool,
    /// The experience settings are set.
    xp_off: bool,
    /// The weather form of the current place's `weather` key: (place index, form id).
    weather_cache: Option<(usize, u32)>,
    /// Main frames since the current place was sent.
    place_frames: u64,
    /// Frames in a row the soak has not been on the play screen.
    away: u32,
    /// When the live file (`NV_SCENE_LIVE`) was last written.
    live_at: Option<std::time::Instant>,
    /// What a look is doing now (`turning`, `walking`), to log it when it changes.
    look_did: &'static str,
    tick: u64,
    hidden: u32,
    /// The places' plugins were looked for in the load order (the places without theirs were skipped).
    plugins_checked: bool,
    /// The load order's hash, once read ([`fork_scene::routes::load_order_hash`]).
    load_hash: Option<String>,
    /// The route the soak at the current place walks: its points and its speed (units a frame).
    walk: Option<(Vec<[f64; 3]>, f64)>,
    /// What was done with each place's route so far, for the routes file.
    route_rows: Vec<RouteRow>,
}

/// Frames the screen must have been steady before a place is sent: the game's first frames still
/// start its threads and read its data.
pub const STEADY_FRAMES: u32 = 120;

/// Frames the play screen must be steady before a later place is sent (the first is sent from the menu,
/// whose first frames start the game's threads; the next ones from a world that is running).
pub const LATER_STEADY_FRAMES: u32 = 5;

/// Frames a soak may spend off the play screen in a row before it fails.
pub const AWAY_FRAMES: u32 = 600;

impl Runner {
    pub fn new(request: Request) -> Runner {
        Runner {
            request,
            next: 0,
            phase: Phase::WaitMenu,
            steady: 0,
            target: [0.0; 3],
            ms: Vec::new(),
            away: 0,
            live_at: None,
            look_did: "",
            place_frames: 0,
            vanity_off: false,
            xp_off: false,
            weather_cache: None,
            trace: std::env::var_os("NV_SCENE_TRACE").is_some(),
            prev_bits: [0; 3],
            scan: None,
            just_sent: false,
            restart_clock: false,
            tick: 0,
            hidden: 0,
            plugins_checked: false,
            load_hash: None,
            walk: None,
            route_rows: Vec::new(),
        }
    }

    pub fn from_env() -> Result<Option<Runner>, String> {
        Ok(Request::from_env()?.map(Runner::new))
    }

    pub fn request(&self) -> &Request {
        &self.request
    }

    /// Before the engine starts: with a picture folder asked for, the drawing layer keeps its frame
    /// readback on (`NV_SHOT`, nothing captured by itself: `NV_SHOT_LIST=0`) so [`Runner::frame`] can
    /// ask for one frame.
    pub fn prepare_environment(&self) {
        if !self.request.menu {
            hook::skip_main_menu();
            if self.request.skip_intro {
                hook::skip_intro_movie();
            }
        }
        // The game's own clock on the engine's virtual one (`NV_REPEATABLE`: one fixed step a frame),
        // so clouds, grass and water move the same way in every run: two runs give identical pictures.
        // `NV_SCENE_REALTIME=1` keeps the real clock.
        if std::env::var_os("NV_REPEATABLE").is_none()
            && std::env::var("NV_SCENE_REALTIME").as_deref() != Ok("1")
        {
            std::env::set_var("NV_REPEATABLE", REPEATABLE_FRAMES);
        }
        if let Some(dir) = &self.request.out {
            if std::env::var_os("NV_SHOT").is_none() {
                std::env::set_var("NV_SHOT", dir);
                std::env::set_var("NV_SHOT_LIST", "0");
            }
        }
    }

    /// One call per `Main::OnIdle`, on the game's main thread inside its frame ([`install`]); returns
    /// the status the run ends with when it ends now (0 when every place was reached,
    /// [`EXIT_SCENE_FAILED`] with the plain line logged when a condition failed).
    pub fn frame(&mut self, engine: &mut engine_core::Engine, now: f64) -> Option<i32> {
        // `NV_SCENE_TRACE=1`: one log line a frame with the player's position as the bits of its floats, so two
        // runs can be diffed for the first frame where their game state differs (nv-rs#479, run-to-run noise).
        if self.trace {
            let player = engine.mem.u32(world::PLAYER_POINTER);
            if player != 0 {
                let at = [0, 4, 8].map(|o| engine.mem.u32(player + world::POSITION_OFFSET + o));
                fork_log::debug!(target: "scenetrace", "t {:08x} {:08x} {:08x}", at[0], at[1], at[2]);
                if let Some((x, y, z, flag)) = world::last_good_position(engine) {
                    fork_log::debug!(target: "scenetrace", "lkg {x:.1} {y:.1} {z:.1} return {flag}");
                }
                if let Some((old, left)) = self.scan {
                    world::scan_for_position(engine, old, left);
                    self.scan = if left > 1 {
                        Some((old, left - 1))
                    } else {
                        None
                    };
                }
                self.prev_bits = at;
            }
        }
        let screen = match host::uncap::screen(engine) {
            host::uncap::Screen::Play => Screen::Play,
            host::uncap::Screen::Menu => Screen::Menu,
            host::uncap::Screen::Loading => Screen::Loading,
        };
        let step = self.step(&mut EngineWorld { engine, screen }, now);
        if self.just_sent {
            self.just_sent = false;
            if self.trace {
                self.scan = Some((self.prev_bits, 6));
            }
        }
        match step {
            Step::Continue => None,
            Step::Reached {
                place,
                pos,
                picture,
            } => {
                fork_log::info!(target: "scene", "scene: place {place} ready; the player stands at {:.1} {:.1} {:.1}{}", pos[0], pos[1], pos[2],
                    picture.map_or(String::new(), |p| format!("; picture {}", p.display())));
                None
            }
            Step::Finished => {
                fork_log::info!(target: "scene", "scene: every place reached; exit status 0");
                Some(0)
            }
            Step::Failed(line) => {
                fork_log::fatal!(target: "scene", "{line}");
                Some(EXIT_SCENE_FAILED)
            }
        }
    }

    /// One call between main's frames; `now` is a clock in seconds.
    pub fn step(&mut self, w: &mut dyn World, now: f64) -> Step {
        if !self.plugins_checked {
            match self.skip_missing_plugins(w) {
                Some(()) => self.plugins_checked = true,
                // The game has not loaded its files yet: nothing is sent before it has.
                None => return Step::Continue,
            }
        }
        let Some(place) = self.request.places.get(self.next) else {
            self.phase = Phase::Done;
            return Step::Finished;
        };
        // New-game items and quest messages open message boxes the whole time; they end every
        // place's wait unless closed (the player is in the world once a place has been sent).
        if (self.next > 0 || !matches!(self.phase, Phase::WaitMenu))
            && w.screen() == Screen::Menu
            && w.dismiss_message()
        {
            fork_log::info!(target: "scene", "scene: a message box was closed");
            self.steady = 0;
            return Step::Continue;
        }
        if self.request.freeze.is_some() && !self.vanity_off {
            // The idle ("vanity") camera orbits the player after `fVanityModeAutoDelay` seconds without input: set it
            // out of reach so a slow machine or a long place file cannot bring the orbit back.
            match w.set_float_setting(VANITY_SETTING, VANITY_OFF_SECONDS) {
                Ok(true) => {
                    self.vanity_off = true;
                    fork_log::info!(target: "scene", "scene: {VANITY_SETTING} set to {VANITY_OFF_SECONDS}");
                }
                Ok(false) => {}
                Err(e) => return Step::Failed(format!("scene: {e}")),
            }
        }
        if self.request.freeze.is_some() && !self.xp_off {
            let mut all = true;
            for name in XP_SETTINGS {
                match w.set_int_setting(name, 0) {
                    Ok(true) => {}
                    Ok(false) => all = false,
                    // A game without the setting (a load order that does not have it) has nothing to switch off.
                    Err(e) => fork_log::debug!(target: "scene", "scene: {e}"),
                }
            }
            if all {
                self.xp_off = true;
                fork_log::info!(target: "scene", "scene: no experience for finding places");
            }
        }
        if let Some((mut hour, mut weather)) = self.request.freeze {
            // A place may hold its own hour and weather.
            if let Some(h) = place.hour {
                hour = h as f32;
            }
            if let Some(name) = &place.weather {
                match self.weather_cache {
                    Some((index, form)) if index == self.next => weather = form,
                    _ => match w.weather_form(name) {
                        Ok(form) if form != 0 => {
                            self.weather_cache = Some((self.next, form));
                            weather = form;
                        }
                        Ok(_) => return Step::Failed(format!("scene: no weather `{name}`")),
                        Err(e) => return Step::Failed(e),
                    },
                }
            }
            w.freeze(hour, weather, self.request.ai);
        }
        if self.request.hide_actors && (self.next > 0 || !matches!(self.phase, Phase::WaitMenu)) {
            // Actors load in with their cells: hide again every 15 frames, and right before the picture.
            self.tick = self.tick.wrapping_add(1);
            if self.tick % 15 == 0 || matches!(self.phase, Phase::Waiting { .. }) {
                let n = w.hide_actors();
                if n != self.hidden {
                    fork_log::info!(target: "scene", "scene: {n} actors hidden");
                    self.hidden = n;
                }
            }
        }
        if !matches!(self.phase, Phase::WaitMenu | Phase::Done) {
            self.place_frames += 1;
        }
        if self.request.freeze.is_some()
            && matches!(
                self.phase,
                Phase::Settling { .. }
                    | Phase::Camera { .. }
                    | Phase::Holding { .. }
                    | Phase::Waiting { .. }
            )
        {
            // From the arrival to the picture the animation clocks stay where they were pinned: how many frames the
            // player took to stand still (the controller's settling differs between routes and runs) no longer
            // shows in the clouds and the sway.
            w.pin_sway_time();
        }
        match self.phase {
            Phase::Done => Step::Finished,
            Phase::WaitMenu => {
                // The first place is sent from the main menu; a later one from play.
                let ready = if self.next == 0 && self.request.menu {
                    w.screen() == Screen::Menu
                } else if self.next == 0 {
                    // No menu is built: the game runs its world from its first frame on.
                    w.screen() != Screen::Loading
                } else {
                    w.screen() == Screen::Play
                };
                if self.next == 0 && !self.request.menu {
                    w.hold_world(true);
                }
                self.steady = if ready { self.steady + 1 } else { 0 };
                let need = if self.next == 0 {
                    STEADY_FRAMES
                } else {
                    LATER_STEADY_FRAMES
                };
                if self.steady < need {
                    return Step::Continue;
                }
                self.steady = 0;
                w.hold_world(false);
                fork_log::info!(target: "scene", "scene: sending the player to {} from the {:?} screen", place.name, w.screen());
                self.live_at = None;
                if let Some(file) = &self.request.live {
                    fork_scene::request::write_live(
                        file,
                        &fork_scene::request::live_line(&place.name, &[]),
                    );
                }
                match w.go_to(place) {
                    Ok(t) => {
                        self.just_sent = true;
                        self.restart_clock = true;
                        self.target = t.pos;
                        self.place_frames = 0;
                        fork_log::info!(target: "scene", "scene: {} resolved to {:.1} {:.1} {:.1}, heading {:.1}, pitch {:.1}", place.name, t.pos[0], t.pos[1], t.pos[2], t.heading, t.pitch);
                        self.phase = Phase::Going { since: now };
                        Step::Continue
                    }
                    Err(e) => Step::Failed(format!("scene: place {}: {e}", place.name)),
                }
            }
            Phase::Going { since } => {
                let since = if std::mem::take(&mut self.restart_clock) {
                    self.phase = Phase::Going { since: now };
                    now
                } else {
                    since
                };
                let arrived = self.arrived(w);
                // Arriving wins over the clock: a player who stands at the place counts even in the step where the time
                // is up, and a frame the screen shows a menu or a load in is only a frame not to decide in.
                let Some(at) = arrived else {
                    if now - since > f64::from(self.request.timeout_s) {
                        let at = w.player().map_or("no player cell".to_string(), |a| {
                            format!("player at {:.0} {:.0} {:.0}", a.pos[0], a.pos[1], a.pos[2])
                        });
                        return Step::Failed(format!(
                            "scene: place {} was not reached within {} s (screen {:?}, top menu {:#x}, {at}, wanted {:.0} {:.0} {:.0})",
                            place.name,
                            self.request.timeout_s,
                            w.screen(),
                            w.top_menu(),
                            self.target[0],
                            self.target[1],
                            self.target[2]
                        ));
                    }
                    return Step::Continue;
                };
                if self.request.freeze.is_some() {
                    w.pin_sway_time();
                }
                self.phase = Phase::Settling {
                    since,
                    last_z: at.pos[2],
                    stable: 0,
                };
                Step::Continue
            }
            Phase::Settling {
                since,
                last_z,
                stable,
            } => {
                if now - since > f64::from(self.request.timeout_s) {
                    return Step::Failed(format!(
                        "scene: place {} was reached but the player did not stand still for {} frames within {} s",
                        place.name, self.request.settle_frames, self.request.timeout_s
                    ));
                }
                let at = match (w.screen(), w.player()) {
                    (Screen::Play, Some(at)) => at,
                    _ => {
                        if self.tick % 60 == 0 {
                            fork_log::debug!(target: "scene", "scene: settling interrupted, screen {:?}, top menu {:#x}", w.screen(), w.top_menu());
                        }
                        self.tick += 1;
                        // A message box or a menu (the new game's item messages) holds the count; only a loading screen
                        // starts it again: the player is not moving while a box is up.
                        let keep = w.screen() == Screen::Menu;
                        self.phase = Phase::Settling {
                            since,
                            last_z,
                            stable: if keep { stable } else { 0 },
                        };
                        return Step::Continue;
                    }
                };
                self.tick += 1;
                if self.tick % 60 == 1 {
                    fork_log::debug!(target: "scene", "scene: settling at {:.2} {:.2} {:.2}, {stable} steady frames", at.pos[0], at.pos[1], at.pos[2]);
                }
                let stable = if (at.pos[2] - last_z).abs() < 0.05 {
                    stable + 1
                } else {
                    0
                };
                if stable < self.request.settle_frames {
                    // The anchor moves only when the count starts again: slow drift is not standing.
                    let anchor = if stable == 0 { at.pos[2] } else { last_z };
                    self.phase = Phase::Settling {
                        since,
                        last_z: anchor,
                        stable,
                    };
                    return Step::Continue;
                }
                if place.camera.is_some() {
                    match w.camera(place, at.pos) {
                        Ok(t) => {
                            fork_log::info!(target: "scene", "scene: {} free camera at {:.1} {:.1} {:.1}, heading {:.1}, pitch {:.1}", place.name, t.pos[0], t.pos[1], t.pos[2], t.heading, t.pitch);
                        }
                        Err(e) => return Step::Failed(format!("scene: place {}: {e}", place.name)),
                    }
                    self.phase = Phase::Camera {
                        since,
                        left: CAMERA_FRAMES,
                        pos: at.pos,
                    };
                    return Step::Continue;
                }
                self.ready(w, place.name.clone(), since, at.pos, now)
            }
            Phase::Camera { since, left, pos } => {
                if now - since > f64::from(self.request.timeout_s) {
                    return Step::Failed(format!(
                        "scene: place {}: the free camera was not held within {} s",
                        place.name, self.request.timeout_s
                    ));
                }
                if let Err(e) = w.camera(place, pos) {
                    return Step::Failed(format!("scene: place {}: {e}", place.name));
                }
                if left > 1 {
                    self.phase = Phase::Camera {
                        since,
                        left: left - 1,
                        pos,
                    };
                    return Step::Continue;
                }
                self.ready(w, place.name.clone(), since, pos, now)
            }
            Phase::Soaking {
                since,
                left,
                last,
                pos,
            } => {
                // A message box or a menu may be up for a moment; a menu that stays is a failure.
                if w.screen() != Screen::Play {
                    self.away += 1;
                    if self.away >= AWAY_FRAMES {
                        return Step::Failed(format!(
                            "scene: place {} left the play screen during the soak and did not come back in {AWAY_FRAMES} frames (screen {:?}, top menu {:#x})",
                            place.name,
                            w.screen(),
                            w.top_menu()
                        ));
                    }
                    self.phase = Phase::Soaking {
                        since,
                        left,
                        last: now,
                        pos,
                    };
                    return Step::Continue;
                }
                self.away = 0;
                if let Some((points, speed)) = &self.walk {
                    // A route: the warm-up stands at its start, the timed frames walk it once at its speed, facing along it.
                    let total = self.request.soak_warmup
                        + self.request.soak_frames.unwrap_or(1) * self.request.soak_passes;
                    if let Some((heading, at, what)) = fork_scene::routes::route_walk_pose(
                        total - left,
                        self.request.soak_warmup,
                        *speed,
                        points,
                    ) {
                        if what != self.look_did {
                            self.look_did = what;
                            fork_log::info!(target: "scene", "scene: place {}: {what}", place.name);
                        }
                        let moved = w.turn_player(heading).and_then(|()| w.move_player(at));
                        if let Err(e) = moved {
                            return Step::Failed(format!("scene: place {}: {e}", place.name));
                        }
                    }
                } else if self.request.look && place.path.is_empty() && place.camera.is_none() {
                    // A look: the player turns once around, then takes a few steps (the engine's stability test).
                    let total = self.request.soak_warmup
                        + self.request.soak_frames.unwrap_or(1) * self.request.soak_passes;
                    let (heading, at, what) = if self.request.look_each_pass {
                        // A bench: the same moves in every timed pass, so the passes and two runs time the same path.
                        fork_scene::look_pass_pose(
                            total - left,
                            self.request.soak_warmup,
                            self.request.soak_frames.unwrap_or(1),
                            place.heading,
                            pos,
                        )
                    } else {
                        fork_scene::look_pose(total - left, total, place.heading, pos)
                    };
                    if what != self.look_did {
                        self.look_did = what;
                        fork_log::info!(target: "scene", "scene: place {}: {what}", place.name);
                    }
                    let moved = look_frame(w, heading, at, what);
                    if let Err(e) = moved {
                        return Step::Failed(format!("scene: place {}: {e}", place.name));
                    }
                } else if !place.path.is_empty() {
                    // A walking bench: this frame's step along the path.
                    let total = self.request.soak_warmup
                        + self.request.soak_frames.unwrap_or(1) * self.request.soak_passes;
                    let done = f64::from(total - left);
                    if let Some(at) = fork_scene::path_point(&place.path, done * place.path_speed) {
                        if let Err(e) = w.move_player(at) {
                            return Step::Failed(format!("scene: place {}: {e}", place.name));
                        }
                    }
                }
                self.ms.push((now - last) * 1000.0);
                // `NV_SCENE_LIVE`: about once a second, the place and the frame rate of the last 60 frames.
                if let Some(file) = &self.request.live {
                    if self
                        .live_at
                        .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(1))
                    {
                        self.live_at = Some(std::time::Instant::now());
                        let from = self.ms.len().saturating_sub(60);
                        let line = fork_scene::request::live_line(&place.name, &self.ms[from..]);
                        fork_scene::request::write_live(file, &line);
                    }
                }
                if left > 1 {
                    self.phase = Phase::Soaking {
                        since,
                        left: left - 1,
                        last: now,
                        pos,
                    };
                    return Step::Continue;
                }
                // The warm-up frames are not timed; each pass of `soak_frames` frames has its own average, and the average
                // reported is the median of them (one slow pass from outside load does not move it).
                let frames = self.request.soak_frames.unwrap_or(1) as usize;
                let warm = (self.request.soak_warmup as usize).min(self.ms.len());
                self.ms.drain(..warm);
                let mut passes: Vec<f64> = self
                    .ms
                    .chunks(frames)
                    .map(|c| c.iter().sum::<f64>() / c.len() as f64)
                    .collect();
                passes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let median = passes[passes.len() / 2];
                let spread = (passes[passes.len() - 1] - passes[0]) / median.max(1e-9) * 100.0;
                let st = frame_stats(&mut self.ms);
                let n = self.ms.len();
                // The 1% low: the frame rate of the slowest 1% of frames (their mean), as the bench reports it.
                let worst = (n / 100).max(1);
                let low1 =
                    1000.0 / (self.ms[n - worst..].iter().sum::<f64>() / worst as f64).max(1e-9);
                let worst01 = (n / 1000).max(1);
                let low01 = 1000.0
                    / (self.ms[n - worst01..].iter().sum::<f64>() / worst01 as f64).max(1e-9);
                let p50 = self.ms[n / 2];
                let hitches = hitch_frames(&self.ms);
                fork_log::info!(target: "scene", "scene: soak {} frames {} avg_ms {:.3} p99_ms {:.2} max_ms {:.2} low1_fps {:.1} passes {} spread_pct {:.2} p50_ms {:.3} low01_fps {:.1} hitches {}", place.name, n, median, st.1, st.2, low1, passes.len(), spread, p50, low01, hitches);
                self.after_ready(w, place.name.clone(), since, pos)
            }
            Phase::Baking {
                since,
                pos,
                tries,
                wait,
            } => {
                if wait > 0 {
                    self.phase = Phase::Baking {
                        since,
                        pos,
                        tries,
                        wait: wait - 1,
                    };
                    return Step::Continue;
                }
                let name = place.name.clone();
                let Some(route) = place.route.clone() else {
                    return self.start_soak(w, name, since, pos, now);
                };
                match bake(w, &route) {
                    PathAnswer::Found(points) => {
                        fork_log::info!(target: "scene", "scene: route {} planned by the game's pathing: {} points, {:.0} units (load order {})",
                            route.name, points.len(), fork_scene::routes::route_length(&points), self.load_hash.as_deref().unwrap_or("?"));
                        self.walk_route(w, &route, points, true);
                        if self.request.route_bake {
                            return self.after_ready(w, name, since, pos);
                        }
                        self.start_soak(w, name, since, pos, now)
                    }
                    PathAnswer::NotYet(why) if tries + 1 < BAKE_TRIES => {
                        fork_log::debug!(target: "scene", "scene: route {}: not planned yet ({why}), asking again", route.name);
                        self.phase = Phase::Baking {
                            since,
                            pos,
                            tries: tries + 1,
                            wait: BAKE_RETRY_FRAMES,
                        };
                        Step::Continue
                    }
                    PathAnswer::NotYet(why) => self.no_path(
                        &route.name,
                        format!("timed out after {BAKE_TRIES} tries: {why}"),
                    ),
                    PathAnswer::NoPath(why) => self.no_path(&route.name, why),
                }
            }
            Phase::Holding { since, until, pos } => {
                if now - since > f64::from(self.request.timeout_s) {
                    return Step::Failed(format!(
                        "scene: place {}: the fixed capture frame was not reached within {} s",
                        place.name, self.request.timeout_s
                    ));
                }
                if self.place_frames < until {
                    return Step::Continue;
                }
                self.after_hold(w, place.name.clone(), since, pos)
            }
            Phase::Waiting {
                since,
                ref bmp,
                pos,
            } => {
                if now - since > f64::from(self.request.timeout_s) {
                    return Step::Failed(format!(
                        "scene: place {}: no picture was written within {} s",
                        place.name, self.request.timeout_s
                    ));
                }
                // The file is written by the drawing thread; a partly written one reads as truncated.
                let Ok(bytes) = std::fs::read(bmp) else {
                    return Step::Continue;
                };
                let Ok(png) = fork_scene::png::bmp_to_png(&bytes) else {
                    return Step::Continue;
                };
                let out = bmp.with_extension("png");
                if let Err(e) = std::fs::write(&out, png) {
                    return Step::Failed(format!("scene: {}: {e}", out.display()));
                }
                let _ = std::fs::remove_file(bmp);
                self.finish(place.name.clone(), pos, Some(out))
            }
        }
    }

    /// The player stands (and the free camera, when there is one, is in place): a soak starts, or the picture is
    /// asked for.
    fn ready(
        &mut self,
        w: &mut dyn World,
        name: String,
        since: f64,
        pos: [f64; 3],
        now: f64,
    ) -> Step {
        fork_log::info!(target: "scene", "scene: place {name} loaded in {:.1} s", now - since);
        // The place's script lines, once, now that it is ready (before a soak and the picture).
        if let Some(place) = self.request.places.get(self.next) {
            if !place.script.is_empty() {
                let (lines, on) = (place.script.clone(), place.script_ref.clone());
                for line in w.run_script(&lines, on.as_deref()) {
                    fork_log::info!(target: "scene", "scene: {name}: {line}");
                }
            }
        }
        self.look_did = "";
        self.walk = None;
        let route = self
            .request
            .places
            .get(self.next)
            .and_then(|p| p.route.clone());
        if let Some(route) = route {
            if self.request.route_bake || self.request.soak_frames.is_some() {
                let hash = self.load_hash(w);
                if !self.request.route_bake && route.baked_for(&hash) {
                    fork_log::info!(target: "scene", "scene: route {} from the place file: {} points", route.name, route.points.len());
                    let points = route.points.clone();
                    self.walk_route(w, &route, points, false);
                } else {
                    fork_log::info!(target: "scene", "scene: route {}: planning it with the game's pathing ({})", route.name,
                        if route.points.is_empty() { "no points in the place file" } else if self.request.route_bake { "asked to" } else { "baked for another load order" });
                    self.phase = Phase::Baking {
                        since,
                        pos,
                        tries: 0,
                        wait: 0,
                    };
                    return Step::Continue;
                }
            }
        }
        self.start_soak(w, name, since, pos, now)
    }

    /// The soak at the place starts (or, without one, the picture is asked for).
    fn start_soak(
        &mut self,
        w: &mut dyn World,
        name: String,
        since: f64,
        pos: [f64; 3],
        now: f64,
    ) -> Step {
        if let Some(frames) = self.request.soak_frames {
            let total = self.request.soak_warmup + frames * self.request.soak_passes;
            self.ms = Vec::with_capacity(total as usize);
            self.phase = Phase::Soaking {
                since,
                left: total,
                last: now,
                pos,
            };
            return Step::Continue;
        }
        self.after_ready(w, name, since, pos)
    }

    /// The place is ready (and soaked): ask for the picture, or finish when there is none to take.
    fn after_ready(&mut self, w: &mut dyn World, name: String, since: f64, pos: [f64; 3]) -> Step {
        if let Some(cells) = w.loaded_cells() {
            fork_log::info!(target: "scene", "scene: {name}: {cells}");
        }
        if let (Some(n), Some(_)) = (self.request.capture_frames, &self.request.out) {
            let until = u64::from(n);
            if self.place_frames > until {
                return Step::Failed(format!("scene: place {name} was ready after {} frames, later than the fixed capture frame {n}", self.place_frames));
            }
            self.phase = Phase::Holding { since, until, pos };
            return Step::Continue;
        }
        match &self.request.out {
            None => self.finish(name, pos, None),
            Some(dir) => {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    return Step::Failed(format!("scene: {}: {e}", dir.display()));
                }
                let bmp = dir.join(format!("{name}.bmp"));
                let _ = std::fs::remove_file(&bmp);
                w.ask_picture(&bmp);
                self.phase = Phase::Waiting { since, bmp, pos };
                Step::Continue
            }
        }
    }

    /// The fixed frame has come: ask for the picture.
    fn after_hold(&mut self, w: &mut dyn World, name: String, since: f64, pos: [f64; 3]) -> Step {
        let Some(dir) = &self.request.out else {
            return self.finish(name, pos, None);
        };
        if let Err(e) = std::fs::create_dir_all(dir) {
            return Step::Failed(format!("scene: {}: {e}", dir.display()));
        }
        let bmp = dir.join(format!("{name}.bmp"));
        let _ = std::fs::remove_file(&bmp);
        w.ask_picture(&bmp);
        self.phase = Phase::Waiting { since, bmp, pos };
        Step::Continue
    }

    /// Takes out of the run every place whose plugin the load order does not have, with a log line for each
    /// (`scene: place NAME skipped: ...`, which the tool counts); `None` while the game's files are not loaded yet.
    fn skip_missing_plugins(&mut self, w: &mut dyn World) -> Option<()> {
        let mut missing = Vec::new();
        for (i, p) in self.request.places.iter().enumerate() {
            if let Some(plugin) = &p.plugin {
                if !w.plugin_loaded(plugin)? {
                    missing.push(i);
                }
            }
        }
        for i in missing.into_iter().rev() {
            let p = self.request.places.remove(i);
            fork_log::info!(target: "scene", "scene: place {} skipped: its plugin {} is not in the load order", p.name, p.plugin.unwrap_or_default());
        }
        Some(())
    }

    /// The load order's hash, read once.
    fn load_hash(&mut self, w: &mut dyn World) -> String {
        if let Some(h) = &self.load_hash {
            return h.clone();
        }
        let plugins = w.load_order().unwrap_or_default();
        let h = fork_scene::routes::load_order_hash(&plugins);
        fork_log::info!(target: "scene", "scene: load order {h} ({} plugins)", plugins.len());
        self.load_hash = Some(h.clone());
        h
    }

    /// The soak at this place walks `points` (planned now when `baked`); the routes file is written, and the route
    /// drawn when asked and the run is not on the real clock.
    fn walk_route(&mut self, w: &mut dyn World, route: &Route, points: Vec<[f64; 3]>, baked: bool) {
        if self.request.draw_route {
            if self.request.realtime {
                fork_log::info!(target: "scene", "scene: route {} not drawn: the run is timed on the real clock", route.name);
            } else {
                w.draw_route(&points);
                fork_log::info!(target: "scene", "scene: route {} drawn with the navmesh", route.name);
            }
        }
        self.record_route(RouteRow::Walked {
            place: route.name.clone(),
            world: route.world.clone(),
            baked,
            plugin_hash: self.load_hash.clone().unwrap_or_default(),
            points: points.clone(),
        });
        self.walk = Some((points, route.speed));
    }

    /// Keeps `row` for the routes file (`NV_SCENE_ROUTES`) and writes the file again.
    fn record_route(&mut self, row: RouteRow) {
        self.route_rows.retain(|r| r.place() != row.place());
        self.route_rows.push(row);
        if let Some(file) = &self.request.routes {
            fork_scene::request::write_live(
                file,
                &fork_scene::routes::routes_json(&self.route_rows),
            );
        }
    }

    /// The game's pathing found no path for the place's route: the place is skipped (logged as `no path`, counted as
    /// skipped by the tool) and the run goes on with the next.
    fn no_path(&mut self, place: &str, why: String) -> Step {
        fork_log::info!(target: "scene", "scene: place {place} skipped: no path ({why})");
        self.record_route(RouteRow::NoPath {
            place: place.to_string(),
            why,
        });
        self.walk = None;
        self.next += 1;
        self.phase = Phase::WaitMenu;
        Step::Continue
    }

    /// Where the player stands when the place has been reached: on the play screen, in the place's cell.
    #[allow(clippy::cast_possible_truncation)]
    fn arrived(&self, w: &mut dyn World) -> Option<Standing> {
        if w.screen() != Screen::Play {
            return None;
        }
        let at = w.player()?;
        let interior = w.target_cell();
        if interior != 0 {
            // An interior: arrived when the player's parent cell is the cell (its coordinates are not a grid).
            (w.player_cell() == interior).then_some(at)
        } else {
            let cell = (
                (at.pos[0] / 4096.0).floor() as i32,
                (at.pos[1] / 4096.0).floor() as i32,
            );
            (cell == fork_scene::cell_of(self.target)).then_some(at)
        }
    }

    fn finish(&mut self, name: String, pos: [f64; 3], picture: Option<std::path::PathBuf>) -> Step {
        self.next += 1;
        self.walk = None;
        self.phase = Phase::WaitMenu;
        Step::Reached {
            place: name,
            pos,
            picture,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fork_scene::PlaceFile;

    struct Fake {
        screen: Screen,
        standing: Option<Standing>,
        sent: Vec<String>,
        refuse: bool,
        asked: Vec<std::path::PathBuf>,
        settings: Vec<(String, f32)>,
        ints: Vec<(String, i32)>,
        /// What the "drawing layer" writes when asked for a picture.
        draw: Option<Vec<u8>>,
        /// The free camera calls: where the player stood each time.
        cameras: Vec<[f64; 3]>,
        /// The positions the player was moved to along a path.
        moves: Vec<[f64; 3]>,
        /// The headings the player was turned to.
        turns: Vec<f64>,
        /// The interior the last place was sent into and the cell the player is in (0: none, an exterior).
        interior: u32,
        in_cell: u32,
        /// Every `hold_world` call.
        held: Vec<bool>,
        /// The load order's plugins; `None` while the game has not loaded its files.
        plugins: Option<Vec<&'static str>>,
        /// The `ai` of every `freeze` call.
        froze: Vec<bool>,
        /// What the pathing answers, one answer a call (then no path).
        paths: std::collections::VecDeque<PathAnswer>,
        /// Every leg asked for: its world, start and end.
        legs: Vec<(String, Option<RouteEnd>, RouteEnd)>,
        /// The routes drawn.
        drawn: Vec<Vec<[f64; 3]>>,
        /// Every run of a place's script lines: the lines and the reference.
        scripts: Vec<(Vec<String>, Option<String>)>,
    }
    impl World for Fake {
        fn run_script(&mut self, lines: &[String], on: Option<&str>) -> Vec<String> {
            self.scripts.push((lines.to_vec(), on.map(str::to_string)));
            Vec::new()
        }
        fn freeze(&mut self, _hour: f32, _weather: u32, ai: bool) {
            self.froze.push(ai);
        }
        fn plugin_loaded(&mut self, name: &str) -> Option<bool> {
            self.plugins
                .as_ref()
                .map(|l| l.iter().any(|p| p.eq_ignore_ascii_case(name)))
        }
        fn hold_world(&mut self, on: bool) {
            self.held.push(on);
        }
        fn turn_player(&mut self, heading: f64) -> Result<(), String> {
            self.turns.push(heading);
            Ok(())
        }
        fn screen(&self) -> Screen {
            self.screen
        }
        fn go_to(&mut self, p: &Place) -> Result<Target, String> {
            if self.refuse {
                return Err("no world".into());
            }
            self.sent.push(p.name.clone());
            Ok(Target {
                pos: p.pos,
                heading: p.heading,
                pitch: p.pitch,
            })
        }
        fn player(&self) -> Option<Standing> {
            self.standing
        }
        fn camera(&mut self, p: &Place, standing: [f64; 3]) -> Result<Target, String> {
            self.cameras.push(standing);
            Ok(Target {
                pos: [standing[0], standing[1], standing[2] + 100.0],
                heading: p.heading,
                pitch: p.pitch,
            })
        }
        fn target_cell(&self) -> u32 {
            self.interior
        }
        fn player_cell(&self) -> u32 {
            self.in_cell
        }
        fn move_player(&mut self, pos: [f64; 3]) -> Result<(), String> {
            self.moves.push(pos);
            Ok(())
        }
        fn set_int_setting(&mut self, name: &str, value: i32) -> Result<bool, String> {
            self.ints.push((name.to_string(), value));
            Ok(true)
        }
        fn set_float_setting(&mut self, name: &str, value: f32) -> Result<bool, String> {
            self.settings.push((name.to_string(), value));
            Ok(true)
        }
        fn load_order(&mut self) -> Option<Vec<String>> {
            self.plugins
                .as_ref()
                .map(|l| l.iter().map(|p| p.to_string()).collect())
        }
        fn find_path(&mut self, world: &str, from: Option<&RouteEnd>, to: &RouteEnd) -> PathAnswer {
            self.legs
                .push((world.to_string(), from.cloned(), to.clone()));
            self.paths
                .pop_front()
                .unwrap_or(PathAnswer::NoPath("nothing more to answer".into()))
        }
        fn draw_route(&mut self, points: &[[f64; 3]]) {
            self.drawn.push(points.to_vec());
        }
        fn ask_picture(&mut self, path: &std::path::Path) {
            self.asked.push(path.to_path_buf());
            if let Some(bytes) = &self.draw {
                std::fs::write(path, bytes).unwrap();
            }
        }
    }

    fn request(timeout_s: u32) -> Request {
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 100\ny = 100\nz = 5\n\
             [[place]]\nname = \"b\"\nworld = \"W\"\nx = 5000\ny = 100\nz = 5\n",
        )
        .unwrap();
        Request {
            places: f.places,
            out: None,
            settle_frames: 1,
            timeout_s,
            freeze: None,
            ai: false,
            capture_frames: None,
            menu: true,
            skip_intro: false,
            live: None,
            hide_actors: false,
            soak_frames: None,
            soak_warmup: 0,
            soak_passes: 1,
            look: false,
            look_each_pass: false,
            routes: None,
            route_bake: false,
            draw_route: false,
            realtime: false,
        }
    }

    /// Steps until the place is sent (the screen steady for [`STEADY_FRAMES`] frames).
    fn send(r: &mut Runner, w: &mut Fake, now: f64) {
        for _ in 0..STEADY_FRAMES {
            r.step(w, now);
        }
    }

    fn fake(screen: Screen) -> Fake {
        Fake {
            screen,
            standing: None,
            sent: vec![],
            refuse: false,
            asked: vec![],
            settings: vec![],
            ints: vec![],
            draw: None,
            cameras: Vec::new(),
            moves: Vec::new(),
            turns: Vec::new(),
            interior: 0,
            in_cell: 0,
            held: Vec::new(),
            froze: Vec::new(),
            plugins: Some(vec!["FalloutNV.esm"]),
            paths: Default::default(),
            legs: Vec::new(),
            drawn: Vec::new(),
            scripts: Vec::new(),
        }
    }

    #[test]
    fn waits_for_the_menu_then_sends_the_first_place_once() {
        let mut r = Runner::new(request(60));
        let mut w = fake(Screen::Loading);
        assert_eq!(r.step(&mut w, 0.0), Step::Continue);
        assert!(w.sent.is_empty());
        w.screen = Screen::Menu;
        for _ in 0..STEADY_FRAMES - 1 {
            assert_eq!(r.step(&mut w, 1.0), Step::Continue);
        }
        assert!(w.sent.is_empty(), "not before the screen has been steady");
        assert_eq!(r.step(&mut w, 2.0), Step::Continue);
        assert_eq!(r.step(&mut w, 2.0), Step::Continue);
        assert_eq!(w.sent, ["a"]);
    }

    #[test]
    fn without_a_menu_the_first_place_is_sent_from_the_play_screen_with_the_world_held_until_then()
    {
        let mut req = request(60);
        req.menu = false;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Loading);
        assert_eq!(r.step(&mut w, 0.0), Step::Continue);
        assert!(w.sent.is_empty(), "not while the game is loading");
        w.screen = Screen::Play;
        for _ in 0..STEADY_FRAMES + 1 {
            r.step(&mut w, 1.0);
        }
        assert_eq!(w.sent, ["a"]);
        let sent_at = w
            .held
            .iter()
            .rposition(|on| !on)
            .expect("released at the send");
        assert!(
            w.held[..sent_at].iter().all(|on| *on),
            "held every frame before"
        );
        assert_eq!(sent_at, w.held.len() - 1, "and not held again");
    }

    #[test]
    fn with_the_menu_the_world_is_never_held() {
        let mut r = Runner::new(request(60));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 1.0);
        assert!(w.held.iter().all(|on| !on));
    }

    #[test]
    fn arrival_needs_play_and_the_cell() {
        let mut r = Runner::new(request(60));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Loading;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        assert_eq!(r.step(&mut w, 1.0), Step::Continue);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [9000.0, 100.0, 5.0],
        });
        assert_eq!(r.step(&mut w, 2.0), Step::Continue);
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        assert_eq!(r.step(&mut w, 3.0), Step::Continue, "now settling");
        assert_eq!(
            r.step(&mut w, 4.0),
            Step::Reached {
                place: "a".into(),
                pos: [100.0, 100.0, 5.0],
                picture: None
            }
        );
    }

    #[test]
    fn an_interior_place_is_reached_when_the_player_is_in_its_cell_wherever_it_stands() {
        let f =
            PlaceFile::parse("version = 1\n[[place]]\nname = \"i\"\ncell = \"Room\"\n").unwrap();
        let mut req = request(60);
        req.places = f.places;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        w.interior = 7;
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        // Standing at coordinates that are in no exterior grid cell of the target, in another cell: not there yet.
        w.in_cell = 3;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        assert_eq!(r.step(&mut w, 1.0), Step::Continue);
        assert_eq!(r.step(&mut w, 1.1), Step::Continue);
        w.in_cell = 7;
        assert_eq!(r.step(&mut w, 2.0), Step::Continue, "now settling");
        assert!(matches!(r.step(&mut w, 3.0), Step::Reached { .. }));
    }

    #[test]
    fn a_place_with_a_camera_holds_it_for_frames_before_it_is_ready() {
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 100\ny = 100\nz = 5\ncamera_dz = 500\n",
        )
        .unwrap();
        let mut req = request(60);
        req.places = f.places;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        let mut steps = 0;
        let reached = loop {
            steps += 1;
            assert!(steps < 200, "never ready");
            if let Step::Reached { .. } = r.step(&mut w, 1.0 + f64::from(steps) * 0.01) {
                break steps;
            }
        };
        // The camera was set when the player stood and held for CAMERA_FRAMES frames more.
        assert_eq!(w.cameras.len() as u32, CAMERA_FRAMES + 1);
        assert!(w.cameras.iter().all(|c| c == &[100.0, 100.0, 5.0]));
        assert!(reached as u32 > CAMERA_FRAMES);
    }

    #[test]
    fn the_second_place_is_sent_from_play_and_the_run_finishes() {
        let mut r = Runner::new(request(60));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        assert!(matches!(r.step(&mut w, 1.5), Step::Reached { .. }));
        send(&mut r, &mut w, 2.0);
        assert_eq!(w.sent, ["a", "b"]);
        w.standing = Some(Standing {
            pos: [5000.0, 100.0, 5.0],
        });
        r.step(&mut w, 3.0);
        assert!(matches!(r.step(&mut w, 3.5), Step::Reached { place, .. } if place == "b"));
        assert_eq!(r.step(&mut w, 4.0), Step::Finished);
    }

    /// A place's script lines run once, when it is ready, on its reference; a place without lines runs none.
    #[test]
    fn a_places_script_lines_run_once_when_it_is_ready() {
        let mut req = request(60);
        req.places[1].script = vec!["kNVSEReset".into(), "PrintC \"x\"".into()];
        req.places[1].script_ref = Some("DocRef".into());
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        assert!(matches!(r.step(&mut w, 1.5), Step::Reached { .. }));
        assert!(w.scripts.is_empty(), "the first place has no lines");
        send(&mut r, &mut w, 2.0);
        w.standing = Some(Standing {
            pos: [5000.0, 100.0, 5.0],
        });
        r.step(&mut w, 3.0);
        assert!(w.scripts.is_empty(), "not before the place is ready");
        assert!(matches!(r.step(&mut w, 3.5), Step::Reached { place, .. } if place == "b"));
        assert_eq!(r.step(&mut w, 4.0), Step::Finished);
        assert_eq!(
            w.scripts,
            [(
                vec!["kNVSEReset".to_string(), "PrintC \"x\"".to_string()],
                Some("DocRef".to_string())
            )]
        );
    }

    #[test]
    fn a_place_not_reached_in_time_fails_with_one_plain_line() {
        let mut r = Runner::new(request(10));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Loading;
        assert_eq!(r.step(&mut w, 5.0), Step::Continue);
        assert_eq!(r.step(&mut w, 14.0), Step::Continue);
        let Step::Failed(line) = r.step(&mut w, 16.0) else {
            panic!("no failure")
        };
        assert!(
            line.contains("place a") && line.contains("10 s") && !line.contains('\n'),
            "{line}"
        );
    }

    /// Sending a place can hold the main thread for minutes (a movie plays, the world loads): the time of the way there
    /// starts when the next frame comes, so a place the player is at is not failed for the time the send took.
    #[test]
    fn the_time_of_the_way_starts_after_the_send_that_held_the_thread() {
        let mut r = Runner::new(request(10));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        // The first frame after the send comes 300 s later.
        assert_eq!(r.step(&mut w, 300.0), Step::Continue, "now settling");
        assert!(matches!(r.step(&mut w, 301.0), Step::Reached { .. }));
    }

    /// A screen that reads as a menu while the player is already there is not an arrival, and only the time it lasts
    /// fails the place; once the play screen is back, standing there counts even past the time.
    #[test]
    fn arriving_counts_in_the_step_the_time_is_up() {
        let mut r = Runner::new(request(10));
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Menu;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        assert_eq!(r.step(&mut w, 1.0), Step::Continue);
        w.screen = Screen::Play;
        assert_eq!(r.step(&mut w, 12.0), Step::Continue, "now settling");
    }

    #[test]
    fn a_refused_send_fails_naming_the_place() {
        let mut r = Runner::new(request(10));
        let mut w = fake(Screen::Menu);
        w.refuse = true;
        for _ in 1..STEADY_FRAMES {
            r.step(&mut w, 0.0);
        }
        assert_eq!(
            r.step(&mut w, 0.0),
            Step::Failed("scene: place a: no world".into())
        );
    }

    fn bmp_2x1() -> Vec<u8> {
        let mut b = b"BM".to_vec();
        b.extend_from_slice(&62u32.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&54u32.to_le_bytes());
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&2i32.to_le_bytes());
        b.extend_from_slice(&(-1i32).to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&32u16.to_le_bytes());
        b.extend_from_slice(&[0; 24]);
        b.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        b
    }

    #[test]
    fn a_fixed_capture_frame_asks_for_the_picture_at_that_frame_whenever_the_place_was_ready() {
        let dir = std::env::temp_dir().join(format!("scene-run-fixed-{}", std::process::id()));
        let mut req = request(60);
        req.out = Some(dir.clone());
        req.capture_frames = Some(20);
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        let mut asked_at = None;
        for i in 1..=40u32 {
            r.step(&mut w, f64::from(i) * 0.01);
            if asked_at.is_none() && !w.asked.is_empty() {
                asked_at = Some(i);
            }
        }
        // Ready after 3 frames, but asked only at the fixed frame (the send itself is frame 0).
        assert_eq!(asked_at, Some(20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_place_ready_after_the_fixed_capture_frame_fails_naming_both() {
        let dir = std::env::temp_dir().join(format!("scene-run-late-{}", std::process::id()));
        let mut req = request(600);
        req.out = Some(dir.clone());
        req.capture_frames = Some(1);
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        r.step(&mut w, 1.1);
        let Step::Failed(line) = r.step(&mut w, 1.2) else {
            panic!("no failure")
        };
        assert!(
            line.contains("later than the fixed capture frame 1"),
            "{line}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_idle_camera_is_set_out_of_reach_once_when_the_world_is_frozen() {
        let mut req = request(60);
        req.freeze = Some((12.0, 1));
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        for _ in 0..5 {
            r.step(&mut w, 0.0);
        }
        assert_eq!(
            w.settings,
            [(VANITY_SETTING.to_string(), VANITY_OFF_SECONDS)]
        );
    }

    #[test]
    fn a_frozen_world_keeps_its_ai_running_only_when_the_request_asks() {
        for ai in [false, true] {
            let mut req = request(60);
            req.freeze = Some((12.0, 1));
            req.ai = ai;
            let mut r = Runner::new(req);
            let mut w = fake(Screen::Menu);
            run_all(&mut r, &mut w);
            assert!(!w.froze.is_empty(), "the world is frozen");
            assert!(w.froze.iter().all(|&a| a == ai), "ai {ai}: {:?}", w.froze);
        }
    }

    #[test]
    fn finding_places_gives_no_experience_in_a_frozen_world_and_only_once() {
        let mut req = request(60);
        req.freeze = Some((12.0, 1));
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        for _ in 0..5 {
            r.step(&mut w, 0.0);
        }
        let want: Vec<(String, i32)> = XP_SETTINGS.iter().map(|n| (n.to_string(), 0)).collect();
        assert_eq!(w.ints, want);
    }

    #[test]
    fn frame_times_are_summarised() {
        let mut ms = [10.0, 20.0, 30.0, 40.0];
        assert_eq!(frame_stats(&mut ms), (25.0, 40.0, 40.0));
        assert_eq!(frame_stats(&mut []), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_soak_runs_its_frames_at_the_place_before_it_ends() {
        let mut req = request(60);
        req.soak_frames = Some(3);
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        r.step(&mut w, 1.1);
        // Three soak frames, then the place is done.
        assert_eq!(r.step(&mut w, 1.2), Step::Continue);
        assert_eq!(r.step(&mut w, 1.3), Step::Continue);
        assert!(matches!(r.step(&mut w, 1.4), Step::Reached { .. }));
    }

    #[test]
    fn a_run_with_a_live_file_tells_the_place_when_sent_and_the_frame_rate_while_it_soaks() {
        let dir = std::env::temp_dir().join(format!("nv-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("live.txt");
        let mut req = request(60);
        req.soak_frames = Some(3);
        req.live = Some(file.clone());
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        let sent = std::fs::read_to_string(&file).unwrap();
        assert!(
            sent.starts_with("a\t0.0"),
            "the place is told when it is sent: {sent:?}"
        );
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        r.step(&mut w, 1.1);
        r.step(&mut w, 1.2);
        let soaking = std::fs::read_to_string(&file).unwrap();
        let (place, fps) = soaking.trim().split_once('\t').unwrap();
        assert_eq!(place, "a");
        assert!(
            fps.parse::<f64>().unwrap() > 0.0,
            "the frame rate: {soaking:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_soak_runs_its_warm_up_and_every_pass_before_it_ends() {
        let mut req = request(60);
        req.soak_frames = Some(3);
        req.soak_warmup = 2;
        req.soak_passes = 2;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        r.step(&mut w, 1.1);
        // 2 + 2 * 3 = 8 frames; the eighth ends the soak.
        for i in 0..7 {
            assert_eq!(r.step(&mut w, 1.2 + f64::from(i) * 0.01), Step::Continue);
        }
        assert!(matches!(r.step(&mut w, 2.0), Step::Reached { .. }));
    }

    #[test]
    fn a_soak_of_a_place_with_a_path_walks_it_a_step_a_frame() {
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 100\ny = 100\nz = 5\npath = [[0, 0, 5], [100, 0, 5]]\npath_speed = 2\n",
        )
        .unwrap();
        let mut req = request(60);
        req.places = f.places;
        req.soak_frames = Some(4);
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        let mut t = 1.0;
        while !matches!(r.step(&mut w, t), Step::Reached { .. }) {
            t += 0.01;
            assert!(t < 5.0);
        }
        let xs: Vec<f64> = w.moves.iter().map(|p| p[0]).collect();
        assert_eq!(xs, [0.0, 2.0, 4.0, 6.0]);
    }

    #[test]
    fn a_hitch_is_a_frame_of_eight_ms_and_twice_the_median() {
        assert_eq!(hitch_frames(&[]), 0);
        assert_eq!(hitch_frames(&[3.0, 3.0, 3.0, 3.0, 7.9, 8.0, 30.0]), 2);
        // Twice the median is more than eight here.
        assert_eq!(hitch_frames(&[10.0, 10.0, 10.0, 15.0, 21.0]), 1);
    }

    #[test]
    fn a_look_turns_the_player_once_around_and_then_takes_steps() {
        let mut req = request(60);
        req.places.truncate(1);
        req.soak_frames = Some(10);
        req.look = true;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        let mut t = 1.0;
        while !matches!(r.step(&mut w, t), Step::Reached { .. }) {
            t += 0.01;
            assert!(t < 5.0);
        }
        // Ten frames: six turn through a whole circle, four walk (and keep the heading).
        assert_eq!(w.turns.len(), 10);
        assert!(
            (w.turns[5] - 0.0).abs() < 1e-6 || (w.turns[5] - 360.0).abs() < 1e-6,
            "{:?}",
            w.turns
        );
        assert_eq!(w.moves.len(), 4);
        assert!((w.moves[3][1] - 120.0).abs() < 1e-6, "{:?}", w.moves);
    }

    /// Runs the request's places one after the other, standing at each as soon as it is sent; the names sent.
    fn run_all(r: &mut Runner, w: &mut Fake) -> Vec<String> {
        let mut t = 0.0;
        loop {
            t += 0.01;
            assert!(t < 50.0, "the run did not end");
            w.screen = if w.sent.is_empty() {
                Screen::Menu
            } else {
                Screen::Play
            };
            if let Some(last) = w.sent.last() {
                let p = r.request().places.iter().find(|p| &p.name == last).unwrap();
                w.standing = Some(Standing { pos: p.pos });
            }
            match r.step(w, t) {
                Step::Finished => return w.sent.clone(),
                Step::Failed(line) => panic!("{line}"),
                _ => {}
            }
        }
    }

    #[test]
    fn a_place_whose_plugin_is_not_in_the_load_order_is_skipped_and_the_others_run() {
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"strip\"\nworld = \"W\"\nx = 100\ny = 100\nz = 5\n\
             [[place]]\nname = \"big-mt\"\nworld = \"B\"\nx = 5000\ny = 100\nz = 5\nplugin = \"OldWorldBlues.esm\"\n\
             [[place]]\nname = \"zion\"\nworld = \"Z\"\nx = 9000\ny = 100\nz = 5\nplugin = \"HonestHearts.esm\"\n",
        )
        .unwrap();
        let mut req = request(60);
        req.places = f.places;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        w.plugins = Some(vec!["FalloutNV.esm", "honesthearts.esm"]);
        assert_eq!(run_all(&mut r, &mut w), ["strip", "zion"]);
        assert_eq!(
            r.request().places.len(),
            2,
            "the skipped place is out of the run"
        );
    }

    #[test]
    fn no_place_is_sent_before_the_game_has_loaded_its_files() {
        let mut req = request(60);
        req.places[1].plugin = Some("OldWorldBlues.esm".into());
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        w.plugins = None;
        for i in 0..STEADY_FRAMES * 3 {
            assert_eq!(r.step(&mut w, f64::from(i) * 0.01), Step::Continue);
        }
        assert!(w.sent.is_empty() && r.request().places.len() == 2);
        w.plugins = Some(vec!["OldWorldBlues.esm"]);
        assert_eq!(run_all(&mut r, &mut w), ["a", "b"]);
    }

    #[test]
    fn a_bench_look_stands_through_the_warm_up_and_makes_the_same_moves_in_every_pass() {
        let mut req = request(60);
        req.places.truncate(1);
        req.soak_frames = Some(10);
        req.soak_warmup = 4;
        req.soak_passes = 2;
        req.look = true;
        req.look_each_pass = true;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        let mut t = 1.0;
        while !matches!(r.step(&mut w, t), Step::Reached { .. }) {
            t += 0.01;
            assert!(t < 5.0);
        }
        // 4 standing frames, then two passes of 10: 6 turning, 2 out, 2 back.
        assert_eq!(w.turns.len(), 24);
        assert!(w.turns[..4].iter().all(|h| *h == 0.0), "{:?}", w.turns);
        assert_eq!(w.turns[4..14], w.turns[14..24], "both passes turn the same");
        assert_eq!(w.moves.len(), 8, "only the walking frames move the player");
        assert_eq!(w.moves[..4], w.moves[4..], "both passes walk the same path");
        assert!((w.moves[1][1] - 110.0).abs() < 1e-9, "{:?}", w.moves);
        assert_eq!(
            w.moves[3],
            [100.0, 100.0, 5.0],
            "a pass ends where it began"
        );
    }

    #[test]
    fn leaving_the_play_screen_during_a_soak_fails() {
        let mut req = request(60);
        req.soak_frames = Some(5);
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0);
        r.step(&mut w, 1.1);
        w.screen = Screen::Menu;
        for t in 0..AWAY_FRAMES - 1 {
            assert_eq!(r.step(&mut w, 1.2 + f64::from(t) * 0.001), Step::Continue);
        }
        let Step::Failed(line) = r.step(&mut w, 9.0) else {
            panic!("no failure")
        };
        assert!(line.contains("left the play screen"), "{line}");
    }

    #[test]
    fn a_picture_is_asked_for_only_once_the_player_stands_still_and_ends_as_a_png() {
        let dir = std::env::temp_dir().join(format!("scene-run-png-{}", std::process::id()));
        let mut req = request(60);
        req.out = Some(dir.clone());
        req.settle_frames = 3;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        r.step(&mut w, 1.0); // in the cell: settling starts
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 9.0],
        }); // still falling: the count starts again
        for t in 0..3 {
            r.step(&mut w, 2.0 + f64::from(t));
            assert!(w.asked.is_empty(), "not while the height still changes");
        }
        // Falls once more, then rests.
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 8.0],
        });
        r.step(&mut w, 6.0);
        for t in 0..2 {
            assert_eq!(r.step(&mut w, 7.0 + f64::from(t)), Step::Continue);
            assert!(w.asked.is_empty());
        }
        assert_eq!(r.step(&mut w, 9.0), Step::Continue);
        assert_eq!(w.asked, [dir.join("a.bmp")]);
        // The drawing layer has not written the frame yet.
        assert_eq!(r.step(&mut w, 10.0), Step::Continue);
        std::fs::write(dir.join("a.bmp"), bmp_2x1()).unwrap();
        let done = r.step(&mut w, 11.0);
        assert_eq!(
            done,
            Step::Reached {
                place: "a".into(),
                pos: [100.0, 100.0, 8.0],
                picture: Some(dir.join("a.png"))
            }
        );
        assert_eq!(&std::fs::read(dir.join("a.png")).unwrap()[..4], b"\x89PNG");
        assert!(!dir.join("a.bmp").exists(), "the BMP is removed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_picture_in_time_fails_with_one_plain_line() {
        let dir = std::env::temp_dir().join(format!("scene-run-none-{}", std::process::id()));
        let mut req = request(10);
        req.out = Some(dir.clone());
        req.settle_frames = 1;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        send(&mut r, &mut w, 0.0);
        w.screen = Screen::Play;
        w.standing = Some(Standing {
            pos: [100.0, 100.0, 5.0],
        });
        for t in 1..4 {
            r.step(&mut w, f64::from(t));
        }
        let Step::Failed(line) = r.step(&mut w, 12.0) else {
            panic!("no failure")
        };
        assert!(
            line.contains("no picture") && line.contains("10 s") && !line.contains('\n'),
            "{line}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two places, the first with a route (`route` is the rest of its `[[route]]` table), soaking `frames` frames after a
    /// warm-up of 2, with the routes file in a fresh folder.
    fn route_request(route: &str, frames: u32, dir: &str) -> (Request, std::path::PathBuf) {
        let f = PlaceFile::parse(&format!(
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 100\ny = 100\nz = 5\n\
             [[place]]\nname = \"b\"\nworld = \"W\"\nx = 5000\ny = 100\nz = 5\n\
             [[route]]\nname = \"a\"\nworld = \"W\"\n{route}"
        ))
        .unwrap();
        let out = std::env::temp_dir().join(format!(
            "fork-scene-run-routes-{dir}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let file = out.join("routes.json");
        let mut req = request(60);
        req.places = f.places;
        req.soak_frames = Some(frames);
        req.soak_warmup = 2;
        req.routes = Some(file.clone());
        (req, file)
    }

    /// Runs to the end; the places reached (soaked).
    fn run_reached(r: &mut Runner, w: &mut Fake) -> Vec<String> {
        let mut reached = Vec::new();
        let mut t = 0.0;
        loop {
            t += 0.01;
            assert!(t < 50.0, "the run did not end");
            w.screen = if w.sent.is_empty() {
                Screen::Menu
            } else {
                Screen::Play
            };
            if let Some(last) = w.sent.last() {
                let p = r.request().places.iter().find(|p| &p.name == last).unwrap();
                w.standing = Some(Standing { pos: p.pos });
            }
            match r.step(w, t) {
                Step::Finished => return reached,
                Step::Failed(line) => panic!("{line}"),
                Step::Reached { place, .. } => reached.push(place),
                Step::Continue => {}
            }
        }
    }

    fn hash_of(w: &Fake) -> String {
        fork_scene::routes::load_order_hash(w.plugins.as_ref().unwrap())
    }

    #[test]
    fn a_route_baked_for_this_load_order_is_walked_from_the_file_and_replaces_the_look() {
        let w0 = fake(Screen::Menu);
        let (mut req, file) = route_request(
            &format!(
                "to = \"T\"\nspeed = 10\nplugin_hash = \"{}\"\npoints = [[0, 0, 5], [0, 1000, 5], [100, 1000, 5]]\n",
                hash_of(&w0)
            ),
            4,
            "file",
        );
        req.look = true;
        req.look_each_pass = true;
        let mut r = Runner::new(req);
        let mut w = w0;
        assert_eq!(run_reached(&mut r, &mut w), ["a", "b"]);
        assert!(w.legs.is_empty(), "no pathing asked");
        // The first place: two warm-up frames at the start, then 10 units a frame north. The second (no route) looks.
        let first: Vec<[f64; 3]> = w.moves.iter().take(6).copied().collect();
        assert_eq!(
            first,
            [
                [0.0, 0.0, 5.0],
                [0.0, 0.0, 5.0],
                [0.0, 10.0, 5.0],
                [0.0, 20.0, 5.0],
                [0.0, 30.0, 5.0],
                [0.0, 40.0, 5.0]
            ]
        );
        assert!(
            w.turns[..6].iter().all(|h| *h == 0.0),
            "facing north along it"
        );
        let rows =
            fork_scene::routes::read_routes_json(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(&rows[0], RouteRow::Walked { place, baked: false, points, .. } if place == "a" && points.len() == 3)
        );
    }

    #[test]
    fn a_route_without_points_or_from_another_load_order_is_planned_leg_by_leg_and_walked() {
        for stored in [
            "",
            "plugin_hash = \"0000000000000000\"\npoints = [[9, 9, 9], [8, 8, 8]]\n",
        ] {
            let (req, file) = route_request(
                &format!("via = [\"V\"]\nto = [1, 2, 3]\nspeed = 50\n{stored}"),
                3,
                "plan",
            );
            let mut r = Runner::new(req);
            let mut w = fake(Screen::Menu);
            w.paths
                .push_back(PathAnswer::Found(vec![[0.0, 0.0, 0.0], [0.0, 100.0, 0.0]]));
            w.paths.push_back(PathAnswer::Found(vec![
                [0.0, 100.0, 0.0],
                [100.0, 100.0, 0.0],
            ]));
            assert_eq!(run_reached(&mut r, &mut w), ["a", "b"]);
            assert_eq!(
                w.legs,
                [
                    ("W".to_string(), None, RouteEnd::Ref("V".into())),
                    (
                        "W".to_string(),
                        Some(RouteEnd::Ref("V".into())),
                        RouteEnd::Point([1.0, 2.0, 3.0])
                    ),
                ]
            );
            assert_eq!(w.moves[2], [0.0, 50.0, 0.0]);
            let rows =
                fork_scene::routes::read_routes_json(&std::fs::read_to_string(&file).unwrap())
                    .unwrap();
            match &rows[0] {
                RouteRow::Walked {
                    baked,
                    points,
                    plugin_hash,
                    ..
                } => {
                    assert!(*baked);
                    assert_eq!(points.len(), 3, "the shared point once");
                    assert_eq!(plugin_hash, &hash_of(&w));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_route_not_planned_yet_is_asked_again_a_little_later() {
        let (req, _) = route_request("to = \"T\"\n", 2, "later");
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        w.paths
            .push_back(PathAnswer::NotYet("navmesh not loaded".into()));
        w.paths
            .push_back(PathAnswer::Found(vec![[0.0; 3], [0.0, 10.0, 0.0]]));
        assert_eq!(run_reached(&mut r, &mut w), ["a", "b"]);
        assert_eq!(w.legs.len(), 2);
    }

    #[test]
    fn no_path_skips_the_place_with_a_line_and_the_run_goes_on() {
        for (answers, why) in [
            (
                vec![PathAnswer::NoPath("no navmesh path".into())],
                "no navmesh path",
            ),
            (
                vec![PathAnswer::NotYet("still loading".into()); BAKE_TRIES as usize],
                "timed out after 12 tries: still loading",
            ),
            (
                vec![PathAnswer::Found(vec![[0.0; 3]])],
                "fewer than two nodes",
            ),
        ] {
            let (req, file) = route_request("to = \"T\"\n", 2, "nopath");
            let mut r = Runner::new(req);
            let mut w = fake(Screen::Menu);
            w.paths = answers.into();
            assert_eq!(run_reached(&mut r, &mut w), ["b"], "{why}");
            assert_eq!(
                w.sent,
                ["a", "b"],
                "the place was visited, then the run went on"
            );
            let rows =
                fork_scene::routes::read_routes_json(&std::fs::read_to_string(&file).unwrap())
                    .unwrap();
            assert!(
                matches!(&rows[0], RouteRow::NoPath { place, why: w } if place == "a" && w.contains(why)),
                "{rows:?}"
            );
        }
    }

    #[test]
    fn a_bake_plans_every_route_again_and_soaks_nowhere() {
        let w0 = fake(Screen::Menu);
        let (mut req, file) = route_request(
            &format!(
                "to = \"T\"\nplugin_hash = \"{}\"\npoints = [[9, 9, 9], [8, 8, 8]]\n",
                hash_of(&w0)
            ),
            5,
            "bake",
        );
        req.route_bake = true;
        req.soak_frames = None;
        let mut r = Runner::new(req);
        let mut w = w0;
        w.paths
            .push_back(PathAnswer::Found(vec![[0.0; 3], [5.0, 0.0, 0.0]]));
        assert_eq!(run_reached(&mut r, &mut w), ["a", "b"]);
        assert_eq!(
            w.legs.len(),
            1,
            "planned although the file had points for this load order"
        );
        assert!(w.moves.is_empty(), "no walk in a bake");
        let rows =
            fork_scene::routes::read_routes_json(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(
            matches!(&rows[0], RouteRow::Walked { baked: true, points, .. } if points[1] == [5.0, 0.0, 0.0])
        );
    }

    #[test]
    fn a_route_is_drawn_only_when_asked_and_never_on_the_real_clock() {
        for (draw, realtime, drawn) in [(false, false, 0), (true, false, 1), (true, true, 0)] {
            let (mut req, _) = route_request("to = \"T\"\n", 2, "draw");
            req.draw_route = draw;
            req.realtime = realtime;
            let mut r = Runner::new(req);
            let mut w = fake(Screen::Menu);
            w.paths
                .push_back(PathAnswer::Found(vec![[0.0; 3], [5.0, 0.0, 0.0]]));
            run_reached(&mut r, &mut w);
            assert_eq!(w.drawn.len(), drawn, "draw {draw}, real clock {realtime}");
        }
    }

    #[test]
    fn a_route_is_not_planned_for_a_run_without_a_soak_or_a_bake() {
        let (mut req, _) = route_request("to = \"T\"\n", 2, "picture");
        req.soak_frames = None;
        let mut r = Runner::new(req);
        let mut w = fake(Screen::Menu);
        assert_eq!(run_reached(&mut r, &mut w), ["a", "b"]);
        assert!(w.legs.is_empty());
    }
}
