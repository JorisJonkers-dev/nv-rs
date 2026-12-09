// SPDX-License-Identifier: GPL-3.0-only
//! The request the engine reads at start, from the environment (as `NV_STOP_AFTER_FRAMES` is).
//!
//! | Variable | Meaning |
//! | --- | --- |
//! | `NV_SCENE` | the place file; setting it turns the scene run on |
//! | `NV_SCENE_PLACES` | comma-separated place names, in the order to visit; default all |
//! | `NV_SCENE_OUT` | the folder the pictures and `scene.json` go to (made if missing) |
//! | `NV_SCENE_SETTLE_FRAMES` | frames rendered after "ready" before the picture (default 30) |
//! | `NV_SCENE_TIMEOUT_S` | seconds a place may take to be ready before the run fails (default 120) |
//! | `NV_SCENE_HOUR` | the game hour the frozen world holds (default 12) |
//! | `NV_SCENE_WEATHER` | the weather's form id in hex the frozen world holds (default 000FFC88) |
//! | `NV_SCENE_ACTORS` | `1` keeps creatures and people in the picture; by default their 3D is hidden |
//! | `NV_SCENE_SOAK_FRAMES` | frames to keep running at each place after it is ready, timing each (a soak or a bench) |
//! | `NV_SCENE_SOAK_WARMUP` | frames run at each place before the timed ones, not timed (default 120: the first frames upload textures and compile pipelines) |
//! | `NV_SCENE_SOAK_PASSES` | timed passes of `NV_SCENE_SOAK_FRAMES` each at a place (default 1); the reported average is the median of the passes' averages |
//! | `NV_SCENE_LOOK` | `1`: the soak at each place is a short look instead of standing still: the player turns once around, then takes a few steps along the way it faces (a place with a `path` or a free camera keeps its own); `pass` (a bench): the warm-up stands, then every timed pass makes the same look, out and back (see [`crate::places::look_pass_pose`]) |
//! | `NV_SCENE_CAPTURE_FRAMES` | take the picture exactly this many main frames after the place was sent (when it is ready sooner it waits; later it fails): the picture then does not depend on the frame the place became ready at |
//! | `NV_SCENE_MENU` | `0` builds no main menu: the player is sent to the first place from the first frame the game runs (not the default for now: its pictures differ slightly from the menu route's and between runs, nv-rs#479); any other value is the menu route: the main menu is built and the first place is sent from it |
//! | `NV_SCENE_INTRO` | `0` plays no movie in a start without the menu: neither the intro sequence (`MoviePlayer::StartSequence`, `00ec16d0`) nor a single movie (`MoviePlayer::Play`, `00ec2320`: the opening quest's `PlayBink "FNVIntro.bik"`, the new game's movie of `PositionPlayer`); any other value leaves them (the default) |
//! | `NV_SCENE_LIVE` | a file the run keeps overwriting, about once a second, with the place it is at and the frame rate of its last frames (`place<TAB>fps`, see [`live_line`]); a window that shows a benchmark's progress reads it |
//! | `NV_SCENE_FREEZE` | `0` leaves the world alone (time, weather, AI, interface) |
//! | `NV_SCENE_AI` | `1` (a bench): the frozen world keeps its AI running, so the people and creatures are processed as well as drawn; the hour, the weather and the interface stay held |
//! | `NV_SCENE_ROUTES` | a file the run writes the route of each place to as it walks it (or finds no path), for a map of the walk (see [`crate::routes::routes_json`]) |
//! | `NV_SCENE_ROUTE_BAKE` | `1`: plan every place's route again with the game's pathing, whatever the place file holds, and move on without a soak (the `route-bake` tool) |
//! | `NV_SCENE_ROUTE_DRAW` | `1` (a debug aid): show the navmesh (`ToggleNavMesh`) and draw the route as temporary debug lines; ignored on the real clock (`NV_SCENE_REALTIME=1`, a bench's timed run) |

use crate::places::{Place, PlaceFile};
use std::path::PathBuf;

pub const FILE: &str = "NV_SCENE";
pub const PLACES: &str = "NV_SCENE_PLACES";
pub const OUT: &str = "NV_SCENE_OUT";
pub const SETTLE: &str = "NV_SCENE_SETTLE_FRAMES";
pub const TIMEOUT: &str = "NV_SCENE_TIMEOUT_S";
pub const HOUR: &str = "NV_SCENE_HOUR";
pub const WEATHER: &str = "NV_SCENE_WEATHER";
pub const FREEZE: &str = "NV_SCENE_FREEZE";
pub const AI: &str = "NV_SCENE_AI";
pub const MENU: &str = "NV_SCENE_MENU";
pub const INTRO: &str = "NV_SCENE_INTRO";
pub const LIVE: &str = "NV_SCENE_LIVE";
pub const ACTORS: &str = "NV_SCENE_ACTORS";
pub const SOAK: &str = "NV_SCENE_SOAK_FRAMES";
pub const SOAK_WARMUP: &str = "NV_SCENE_SOAK_WARMUP";
pub const SOAK_PASSES: &str = "NV_SCENE_SOAK_PASSES";
pub const LOOK: &str = "NV_SCENE_LOOK";
pub const CAPTURE_FRAMES: &str = "NV_SCENE_CAPTURE_FRAMES";
pub const ROUTES: &str = "NV_SCENE_ROUTES";
pub const ROUTE_BAKE: &str = "NV_SCENE_ROUTE_BAKE";
pub const ROUTE_DRAW: &str = "NV_SCENE_ROUTE_DRAW";
pub const REALTIME: &str = "NV_SCENE_REALTIME";

/// A scene run: which places, where the pictures go, and the ready condition's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub places: Vec<Place>,
    pub out: Option<PathBuf>,
    pub settle_frames: u32,
    pub timeout_s: u32,
    /// The frozen world: `Some((hour, weather form id))`, `None` for the world left alone.
    pub freeze: Option<(f32, u32)>,
    /// The frozen world keeps AI processing on (`NV_SCENE_AI=1`, a bench); otherwise freezing switches it off.
    pub ai: bool,
    /// Hide the 3D of every actor (not the player) in the cells around the place.
    pub hide_actors: bool,
    /// Frames to run at each place after it is ready; the frame times are logged.
    pub soak_frames: Option<u32>,
    /// Frames before the timed ones that are not timed.
    pub soak_warmup: u32,
    /// Timed passes of `soak_frames` frames each.
    pub soak_passes: u32,
    /// The soak turns the player once around and takes a few steps (see [`crate::places::look_pose`]).
    pub look: bool,
    /// The look is made again in each timed pass, the warm-up standing (`NV_SCENE_LOOK=pass`, a bench).
    pub look_each_pass: bool,
    /// Take the picture this many frames after the place was sent.
    pub capture_frames: Option<u32>,
    /// Build the main menu and send the first place from it (the default); false builds no menu (`NV_SCENE_MENU=0`).
    pub menu: bool,
    /// Play no movie: the intro sequence of `main` and every single movie (only without the menu).
    pub skip_intro: bool,
    /// The file the place and the current frame rate are written to (`NV_SCENE_LIVE`).
    pub live: Option<PathBuf>,
    /// The file the walked routes are written to (`NV_SCENE_ROUTES`).
    pub routes: Option<PathBuf>,
    /// Plan every route again and do not soak (`NV_SCENE_ROUTE_BAKE=1`).
    pub route_bake: bool,
    /// Show the navmesh and draw each route (`NV_SCENE_ROUTE_DRAW=1`), when the run is not on the real clock.
    pub draw_route: bool,
    /// The run keeps the real clock (`NV_SCENE_REALTIME=1`, a bench's timed run).
    pub realtime: bool,
}

/// The live line for `place`: its name, a tab and the frame rate of the frames in `recent_ms` (frame times in
/// milliseconds), 0 when there are none.
pub fn live_line(place: &str, recent_ms: &[f64]) -> String {
    let total: f64 = recent_ms.iter().sum();
    let fps = if recent_ms.is_empty() || total <= 0.0 {
        0.0
    } else {
        1000.0 * recent_ms.len() as f64 / total
    };
    format!("{place}\t{fps:.1}\n")
}

/// Replaces the content of `file` with `line` in one step (written beside it, then renamed), so a reader never sees half
/// a line. A failure is not the run's: nothing is reported.
pub fn write_live(file: &std::path::Path, line: &str) {
    let tmp = file.with_extension("tmp");
    if std::fs::write(&tmp, line).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

impl Request {
    /// From a lookup of variables: `Ok(None)` when `NV_SCENE` is unset or empty, an error with a plain
    /// message for a file that cannot be read or parsed or any bad value.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Option<Request>, String> {
        let Some(file) = var(FILE)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{FILE}={file}: {e}"))?;
        let parsed = PlaceFile::parse(&text).map_err(|e| format!("{FILE}={file}: {e}"))?;
        let names: Vec<String> = var(PLACES)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect();
        let places = parsed
            .select(&names)
            .map_err(|e| format!("{PLACES}: {e}"))?
            .into_iter()
            .cloned()
            .collect();
        let number = |name: &str, default: u32| match var(name)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            None => Ok(default),
            Some(v) => v
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("{name}={v}: a whole number above 0")),
        };
        let freeze = match var(FREEZE).as_deref().map(str::trim) {
            Some("0") => None,
            _ => {
                let hour = match var(HOUR)
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                {
                    None => 12.0,
                    Some(v) => v
                        .parse::<f32>()
                        .ok()
                        .filter(|h| (0.0..24.0).contains(h))
                        .ok_or_else(|| format!("{HOUR}={v}: an hour from 0 up to 24"))?,
                };
                let weather = match var(WEATHER)
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                {
                    None => 0x000f_fc88,
                    Some(v) => u32::from_str_radix(v.trim_start_matches("0x"), 16)
                        .ok()
                        .filter(|w| *w != 0)
                        .ok_or_else(|| format!("{WEATHER}={v}: a form id in hex"))?,
                };
                Some((hour, weather))
            }
        };
        Ok(Some(Request {
            places,
            out: var(OUT)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            settle_frames: number(SETTLE, 30)?,
            timeout_s: number(TIMEOUT, 120)?,
            freeze,
            capture_frames: match var(CAPTURE_FRAMES)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            {
                None => None,
                Some(v) => Some(
                    v.parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("{CAPTURE_FRAMES}={v}: a whole number above 0"))?,
                ),
            },
            soak_frames: match var(SOAK)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            {
                None => None,
                Some(v) => Some(
                    v.parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("{SOAK}={v}: a whole number above 0"))?,
                ),
            },
            soak_warmup: match var(SOAK_WARMUP)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            {
                None => 120,
                Some(v) => v
                    .parse::<u32>()
                    .map_err(|_| format!("{SOAK_WARMUP}={v}: a whole number"))?,
            },
            soak_passes: number(SOAK_PASSES, 1)?.max(1),
            look: matches!(var(LOOK).as_deref().map(str::trim), Some("1" | "pass")),
            look_each_pass: var(LOOK).as_deref().map(str::trim) == Some("pass"),
            menu: var(MENU).as_deref().map(str::trim) != Some("0"),
            skip_intro: var(INTRO).as_deref().map(str::trim) == Some("0"),
            live: var(LIVE)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            hide_actors: var(ACTORS).as_deref().map(str::trim) != Some("1"),
            ai: var(AI).as_deref().map(str::trim) == Some("1"),
            routes: var(ROUTES)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            route_bake: var(ROUTE_BAKE).as_deref().map(str::trim) == Some("1"),
            draw_route: var(ROUTE_DRAW).as_deref().map(str::trim) == Some("1"),
            realtime: var(REALTIME).as_deref().map(str::trim) == Some("1"),
        }))
    }

    /// [`Request::read`] of the process's environment.
    pub fn from_env() -> Result<Option<Request>, String> {
        Self::read(|n| std::env::var(n).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn file(dir: &std::path::Path) -> String {
        let p = dir.join("places.toml");
        std::fs::write(
            &p,
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx=1\ny=2\nz=3\n[[place]]\nname = \"b\"\nworld = \"W\"\nx=4\ny=5\nz=6\n",
        )
        .unwrap();
        p.display().to_string()
    }

    #[test]
    fn the_live_line_names_the_place_and_the_rate_of_the_recent_frames() {
        assert_eq!(live_line("novac", &[10.0, 10.0]), "novac\t100.0\n");
        assert_eq!(live_line("novac", &[]), "novac\t0.0\n");
        let dir = tmp("live");
        let file = dir.join("live.txt");
        write_live(&file, "a\t1.0\n");
        write_live(&file, "b\t2.0\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "b\t2.0\n");
        assert!(!file.with_extension("tmp").exists());
    }

    #[test]
    fn the_live_file_is_read_from_nv_scene_live() {
        let d = tmp("liveenv");
        let f = file(&d);
        let r = with(&[(FILE, f.clone()), (LIVE, "/x/live.txt".into())])
            .unwrap()
            .unwrap();
        assert_eq!(r.live, Some(PathBuf::from("/x/live.txt")));
        assert_eq!(with(&[(FILE, f)]).unwrap().unwrap().live, None);
    }

    fn with(vars: &[(&str, String)]) -> Result<Option<Request>, String> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        Request::read(|n| m.get(n).cloned())
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fork-scene-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn unset_or_empty_is_off() {
        assert_eq!(with(&[]).unwrap(), None);
        assert_eq!(with(&[(FILE, " ".into())]).unwrap(), None);
    }

    #[test]
    fn the_menu_is_built_unless_nv_scene_menu_is_0() {
        let d = tmp("menu");
        let f = file(&d);
        assert!(with(&[(FILE, f.clone())]).unwrap().unwrap().menu);
        assert!(
            with(&[(FILE, f.clone()), (MENU, "1".into())])
                .unwrap()
                .unwrap()
                .menu
        );
        assert!(
            !with(&[(FILE, f), (MENU, "0".into())])
                .unwrap()
                .unwrap()
                .menu
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn all_places_and_the_defaults() {
        let d = tmp("all");
        let r = with(&[(FILE, file(&d))]).unwrap().unwrap();
        assert_eq!(r.places.len(), 2);
        assert_eq!((r.settle_frames, r.timeout_s, r.out), (30, 120, None));
        assert_eq!(r.freeze, Some((12.0, 0x000f_fc88)));
        assert!(r.hide_actors);
    }

    #[test]
    fn named_places_keep_their_order_and_the_numbers_are_read() {
        let d = tmp("named");
        let r = with(&[
            (FILE, file(&d)),
            (PLACES, "b, a".into()),
            (OUT, "/x".into()),
            (SETTLE, "5".into()),
            (TIMEOUT, "9".into()),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            r.places.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert_eq!(
            (r.settle_frames, r.timeout_s, r.out),
            (5, 9, Some(PathBuf::from("/x")))
        );
    }

    #[test]
    fn the_frozen_world_has_its_hour_and_weather_or_is_off() {
        let d = tmp("freeze");
        let r = with(&[
            (FILE, file(&d)),
            (HOUR, "6.5".into()),
            (WEATHER, "0x1234".into()),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(r.freeze, Some((6.5, 0x1234)));
        let off = with(&[(FILE, file(&d)), (FREEZE, "0".into())])
            .unwrap()
            .unwrap();
        assert_eq!(off.freeze, None);
    }

    #[test]
    fn actors_stay_in_the_picture_only_when_asked() {
        let d = tmp("actors");
        let keep = with(&[(FILE, file(&d)), (ACTORS, "1".into())])
            .unwrap()
            .unwrap();
        assert!(!keep.hide_actors);
    }

    #[test]
    fn the_ai_runs_in_a_frozen_world_only_when_asked() {
        let d = tmp("ai");
        let on = with(&[(FILE, file(&d)), (AI, "1".into())])
            .unwrap()
            .unwrap();
        assert!(
            on.ai && on.freeze.is_some(),
            "the world stays frozen, its AI runs"
        );
        let off = with(&[(FILE, file(&d))]).unwrap().unwrap();
        assert!(!off.ai);
    }

    #[test]
    fn a_look_is_asked_for_with_one() {
        let d = tmp("look");
        let on = with(&[(FILE, file(&d)), (LOOK, "1".into())])
            .unwrap()
            .unwrap();
        assert!(on.look && !on.look_each_pass);
        let off = with(&[(FILE, file(&d))]).unwrap().unwrap();
        assert!(!off.look && !off.look_each_pass);
        let bench = with(&[(FILE, file(&d)), (LOOK, " pass ".into())])
            .unwrap()
            .unwrap();
        assert!(bench.look && bench.look_each_pass);
    }

    #[test]
    fn the_routes_file_the_bake_and_the_drawing_are_read() {
        let d = tmp("routes");
        let f = file(&d);
        let r = with(&[(FILE, f.clone())]).unwrap().unwrap();
        assert_eq!(
            (r.routes.clone(), r.route_bake, r.draw_route, r.realtime),
            (None, false, false, false)
        );
        let r = with(&[
            (FILE, f),
            (ROUTES, "/x/routes.json".into()),
            (ROUTE_BAKE, "1".into()),
            (ROUTE_DRAW, "1".into()),
            (REALTIME, "1".into()),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(r.routes, Some(PathBuf::from("/x/routes.json")));
        assert!(r.route_bake && r.draw_route && r.realtime);
    }

    #[test]
    fn the_soak_length_is_a_positive_whole_number() {
        let d = tmp("soak");
        let r = with(&[(FILE, file(&d)), (SOAK, "500".into())])
            .unwrap()
            .unwrap();
        assert_eq!(r.soak_frames, Some(500));
        assert!(with(&[(FILE, file(&d)), (SOAK, "0".into())])
            .unwrap_err()
            .contains("NV_SCENE_SOAK_FRAMES=0"));
    }

    #[test]
    fn bad_input_is_refused_with_the_variable_named() {
        let d = tmp("bad");
        for (vars, want) in [
            (
                vec![(FILE, "/no/such/file".to_string())],
                "NV_SCENE=/no/such/file",
            ),
            (
                vec![(FILE, file(&d)), (PLACES, "zzz".into())],
                "NV_SCENE_PLACES",
            ),
            (
                vec![(FILE, file(&d)), (SETTLE, "0".into())],
                "NV_SCENE_SETTLE_FRAMES=0",
            ),
            (
                vec![(FILE, file(&d)), (TIMEOUT, "x".into())],
                "NV_SCENE_TIMEOUT_S=x",
            ),
        ] {
            let e = with(&vars).unwrap_err();
            assert!(e.contains(want), "{e}");
        }
    }
}
