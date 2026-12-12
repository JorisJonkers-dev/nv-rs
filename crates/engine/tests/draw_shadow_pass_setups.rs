//! The shadow light shader's two pass set-ups `SetupGeometryConstants` reaches by address (`00b7ad00` for the pass
//! types 4 and 5, `00b7ce90` for 0x250 and 0x251), on the drawing thread (nv-rs#811). Both pick the type's pass from
//! the pass table, put textures on its stages and make it the current pass (`0126f74c`): all of it the draw's own
//! state while a packet is open. The translations wrote them in guest memory, so on the `nv-draw` helper they wrote
//! main's current pass and main's stage textures, and the draw's own copy kept the pass of before.
//!
//! Three checks, no game files: the typed set-ups against the translations (Diff); the set-ups on the drawing side
//! with the packet scribbled (POISON) give what they give with no packet; and the set-ups on a real engine thread,
//! the packet handed to it as the drawing helper gets it, while main begins a pass of its own on the same stage.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{memory_digest_beside_stack, Case, Diff, Input};
use engine_core::typed::{leaf, OTHER_THREADS};
use engine_core::{entry, exe::Import, real_threads, Engine, Ret};
use engine_typed::draw::{self, capture, setups, statics};
use engine_typed::{render, shader};
use std::sync::Mutex;

const CURRENT_PASS: u32 = 0x0126_f74c;
const PASS_TABLE: u32 = 0x011f_dff8;
/// The texture types 4 and 5 take without one of their own.
const SHADOW_FALLBACK: u32 = 0x011f_952c;
/// The render-state lock counters (`011ff9d8`): counter 0 held, so the alpha-test setters count and send nothing.
const LOCK_COUNTERS: u32 = 0x011f_f9d8;
/// The address mode pairs (`0126f0b0`).
const ADDRESS_MODES: u32 = 0x0126_f0b0;
/// Stand-ins: the property's clamp mode (slot 0xe0), the shader's stage binding (slot 0x108) and the device's
/// `SetRenderState` (slot 0xe4).
const CLAMP_MODE: u32 = 0x00ff_4000;
const BIND_STAGES: u32 = 0x00ff_4010;
const DEVICE_STATE: u32 = 0x00ff_4020;
/// The render state cache `00e7f7c0` answers (`0126f728`), its two slots the special set-up calls (0x5c `00e887d0`,
/// 0x68 `00e88780`) and its device (+0x10f8).
const STATE_CACHE: u32 = 0x0126_f728;
/// Where the stand-ins fold what they are asked, so the calls compare.
const MARK: u32 = 0x0300_0000;
/// The clamp mode the property answers.
const MODE: u32 = 2;

fn ret(eax: u32) -> Ret {
    Ret {
        eax,
        ..Ret::default()
    }
}

/// The property's clamp mode: [`MODE`], the call folded into [`MARK`].
fn clamp_mode(e: &mut Engine, a: &[u32]) -> Ret {
    let h = e.mem.u32(MARK).wrapping_mul(31).wrapping_add(a[0]);
    e.mem.set_u32(MARK, h);
    ret(MODE)
}

/// The shader's slot 0x108: the call folded into [`MARK`].
fn bind_stages(e: &mut Engine, a: &[u32]) -> Ret {
    let h = e.mem.u32(MARK).wrapping_mul(37).wrapping_add(a[0]);
    e.mem.set_u32(MARK, h);
    ret(0)
}

/// The device's `SetRenderState(state, value)`: folded into [`MARK`].
fn device_state(e: &mut Engine, a: &[u32]) -> Ret {
    let h = e.mem.u32(MARK).wrapping_mul(41).wrapping_add(a[1]);
    e.mem.set_u32(MARK, h.wrapping_mul(43).wrapping_add(a[2]));
    ret(0)
}

fn map_once(e: &mut Engine, page: u32, size: u32) {
    if !e.mem.is_mapped(page) {
        e.map(page, size);
    }
}

/// An object whose vtable's slot `slot` is `f`.
fn object_with(e: &mut Engine, size: u32, slot: u32, f: u32) -> u32 {
    let vt = e.mem.alloc(0x200);
    e.mem.set_u32(vt + slot, f);
    let o = e.mem.alloc(size);
    e.mem.set_u32(o, vt);
    o
}

/// What a world was made with.
#[derive(Clone, Copy, Debug)]
struct Shape {
    kind: u16,
    with_block: bool,
    texture: u32,
    with_rendering: bool,
    value: u32,
}

/// The objects of a world.
#[derive(Clone, Copy)]
struct World {
    shader: u32,
    property: u32,
    rendering: u32,
    pass: u32,
    stages: [u32; 2],
}

/// The pass for `shape.kind` in the pass table (two stages, each with a state cache), a rendering object of that type,
/// a shader property with a texture 0 (+0xb0) whose +0xdc block holds the textures (+8, +0x6c), an alpha reference
/// (+0x70) and four render state values (+0x5c to +0x68, half of them the cached ones), a shader answering its slot
/// 0x108, the render state cache with its device, the fallback texture and the exe's address-mode table.
fn world(e: &mut Engine, s: Shape) -> World {
    map_once(e, 0x011f_4000, 0xd000);
    map_once(e, 0x0126_f000, 0x1000);
    map_once(e, 0x011a_d000, 0x1000);
    map_once(e, MARK, 0x1000);
    e.register(CLAMP_MODE, clamp_mode);
    e.register(BIND_STAGES, bind_stages);
    e.register(DEVICE_STATE, device_state);
    let device = object_with(e, 0x10, 0xe4, DEVICE_STATE);
    let cache_vtable = e.mem.alloc(0x200);
    e.mem.set_u32(cache_vtable + 0x5c, 0x00e8_87d0);
    e.mem.set_u32(cache_vtable + 0x68, 0x00e8_8780);
    let cache = e.mem.alloc(0x1200);
    e.mem.set_u32(cache, cache_vtable);
    e.mem.set_u32(cache + 0x10f8, device);
    // The cached blend states: the source as the block gives it (not sent), the destination another.
    e.mem.set_u32(cache + 0x120 + 8 * 0x13, 0x5c);
    e.mem.set_u32(cache + 0x120 + 8 * 0x14, 7);
    e.mem.set_u32(STATE_CACHE, cache);
    e.mem.set_u32(LOCK_COUNTERS, 1);
    e.mem.set_u32(ADDRESS_MODES + 8 * MODE, 3);
    e.mem.set_u32(ADDRESS_MODES + 8 * MODE + 4, 1);
    e.mem.set_u32(SHADOW_FALLBACK, 0x7e00_952c);
    let stage_array = e.mem.alloc(8);
    let mut stages = [0u32; 2];
    for (k, stage) in (0u32..).zip(stages.iter_mut()) {
        *stage = e.mem.alloc(0x70);
        let cache = e.mem.alloc(0x100);
        e.mem.set_u32(*stage + 0x10, cache);
        e.mem.set_u32(*stage + 8, 0x5eed_0008 + k);
        e.mem.set_u32(stage_array + 4 * k, *stage);
    }
    let pass = e.mem.alloc(0x60);
    e.mem.set_u32(pass + 0x18, 2);
    e.mem.set_u32(pass + 0x24, stage_array);
    e.mem.set_u32(PASS_TABLE + 4 * u32::from(s.kind), pass);
    let rendering = if s.with_rendering {
        let r = e.mem.alloc(0x10);
        e.mem.set_u16(r + 4, s.kind);
        r
    } else {
        0
    };
    let property = object_with(e, 0xe0, 0xe0, CLAMP_MODE);
    if s.with_block {
        let block = e.mem.alloc(0x80);
        e.mem.set_u32(block + 0x6c, s.texture);
        e.mem.set_u32(block + 0x70, s.value);
        e.mem.set_u32(block + 8, s.texture ^ 0x0100_0000);
        for offset in [0x5cu32, 0x60, 0x64, 0x68] {
            e.mem.set_u32(block + offset, offset ^ s.value);
        }
        e.mem.set_u32(property + 0xdc, block);
    }
    let textures = e.mem.alloc(4);
    e.mem.set_u32(textures, 0x7e00_3230);
    e.mem.set_u32(property + 0xb0, textures);
    let shader = object_with(e, 0x10, 0x108, BIND_STAGES);
    World {
        shader,
        property,
        rendering,
        pass,
        stages,
    }
}

fn shape_of(c: &Case, kinds: [u16; 2]) -> Shape {
    Shape {
        kind: kinds[c.word(0) as usize & 1],
        with_block: c.word(1) != 0,
        texture: c.word(2),
        with_rendering: c.word(3) != 0,
        value: c.word(4),
    }
}

const INPUTS: &[Input] = &[
    Input::Of(&[0, 1]),
    Input::Of(&[1, 0]),
    Input::Of(&[0, 0x7e00_006c]),
    Input::Of(&[1, 0]),
    Input::Of(&[0, 0x80, 0xff]),
];

/// The typed set-up of the types 4 and 5 against the translation.
#[test]
fn pass_setup_shadow_matches_the_translation() {
    Diff::new(entry!(
        0x00b7_ad00,
        setups::pass_setup_shadow(Ptr, u32, u32, u32)
    ))
    .family(&leaf::LEAVES)
    .family(&shader::SHADER)
    .family(&render::RENDER)
    .family(&draw::DRAW)
    .control_words(&[OTHER_THREADS])
    .inputs(INPUTS)
    .setup(|e, c| {
        let w = world(e, shape_of(c, [4, 5]));
        vec![w.shader, 0, w.property, w.rendering]
    })
    .run()
    .assert_same();
}

/// The typed set-up of the types 0x250 and 0x251 against the translation (which ran the land values' translation and
/// the cache's blend states by address too).
#[test]
fn pass_setup_special_matches_the_translation() {
    Diff::new(entry!(
        0x00b7_ce90,
        setups::pass_setup_special(Ptr, u32, u32, u32)
    ))
    .family(&leaf::LEAVES)
    .family(&shader::SHADER)
    .family(&render::RENDER)
    .family(&draw::DRAW)
    .control_words(&[OTHER_THREADS])
    .inputs(INPUTS)
    .setup(|e, c| {
        let w = world(e, shape_of(c, [0x250, 0x251]));
        vec![w.shader, 0, w.property, w.rendering]
    })
    .run()
    .assert_same();
}

/// The render state cache's blend states (`00e887d0`) against the translation: each state sent when it is not the
/// cached one, and cached.
#[test]
fn blend_states_match_the_translation() {
    Diff::new(entry!(
        0x00e8_87d0,
        shader::state::set_blend_states(Ptr<_>, u32, u32, u32, u32)
    ))
    .family(&leaf::LEAVES)
    .family(&shader::SHADER)
    .control_words(&[OTHER_THREADS])
    .inputs(&[Input::Of(&[0x5c, 1, 2]), Input::Of(&[7, 5, 0x5c])])
    .setup(|e, c| {
        world(e, full_shape(4, 0));
        let cache = e.mem.u32(STATE_CACHE);
        vec![cache, c.word(0), c.word(1), 0, 0]
    })
    .run()
    .assert_same();
}

/// What the cut takes for the set-ups: the own state (the global blocks, the constant entries, the shader statics with
/// the pass table) and every pass of the table's stages.
fn cut_for_setups(e: &mut Engine) {
    assert!(capture::begin(e), "a packet was left open");
    for (lo, hi) in statics::GLOBAL_BLOCKS {
        capture::own(e, lo, 0, hi - lo);
    }
    statics::take_pass_state(e);
    statics::take_pass_objects(e, None);
    let cache = e.mem.u32(STATE_CACHE);
    capture::own(e, cache, 4, 0x1200);
}

/// Which set-up a check runs, with the arguments' first word.
#[derive(Clone, Copy, Debug)]
enum Setup {
    Shadow,
    Special,
}

impl Setup {
    fn address(self) -> u32 {
        match self {
            Setup::Shadow => 0x00b7_ad00,
            Setup::Special => 0x00b7_ce90,
        }
    }

    fn kinds(self) -> [u16; 2] {
        match self {
            Setup::Shadow => [4, 5],
            Setup::Special => [0x250, 0x251],
        }
    }
}

/// The set-up called by address (as `SetupGeometryConstants` reaches it) on `e`.
fn call_setup(e: &mut Engine, setup: Setup, w: &World) {
    e.call(
        setup.address(),
        &args![w.shader, 0u32, w.property, w.rendering],
    );
}

fn full_shape(kind: u16, texture: u32) -> Shape {
    Shape {
        kind,
        with_block: true,
        texture,
        with_rendering: true,
        value: 0x80,
    }
}

/// With the packet open and scribbled (POISON) the set-ups give what they give with no packet: every write to the
/// stages and the current pass goes to the own state.
#[test]
fn the_setups_write_through_the_packet() {
    for setup in [Setup::Shadow, Setup::Special] {
        for kind in setup.kinds() {
            for texture in [0, 0x7e00_006c] {
                for scribble in [capture::SCRIBBLE, capture::SCRIBBLE_OTHER] {
                    let s = full_shape(kind, texture);
                    let mut plain = Engine::new();
                    let w = world(&mut plain, s);
                    plain.with_stack(4, |_, _| ());
                    call_setup(&mut plain, setup, &w);
                    let mut poisoned = Engine::new();
                    let v = world(&mut poisoned, s);
                    poisoned.with_stack(4, |_, _| ());
                    cut_for_setups(&mut poisoned);
                    capture::poison(&mut poisoned, scribble);
                    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        call_setup(&mut poisoned, setup, &v);
                    }));
                    let report = capture::end(&mut poisoned);
                    if let Err(stop) = out {
                        let text = stop.downcast_ref::<String>().cloned().unwrap_or_default();
                        panic!("{setup:?} {kind:#x}: the set-up read past the packet: {text}");
                    }
                    assert_eq!(
                        memory_digest_beside_stack(&plain),
                        memory_digest_beside_stack(&poisoned),
                        "{setup:?} {kind:#x} {scribble:#x}: the memory differs"
                    );
                    assert_eq!(
                        (report.misses, report.written),
                        (0, 0),
                        "{setup:?} {kind:#x} {scribble:#x}: {report:?}"
                    );
                }
            }
        }
    }
}

// ---- On a real thread, beside main ----

const CREATE: u32 = 0x00fd_f200;
const WAIT: u32 = 0x00fd_f204;
const HELPER: u32 = 0x0310_0000;

/// The packet on its way to the helper and back, as the drawing thread's slot carries it.
static HANDED: Mutex<Option<capture::Detached>> = Mutex::new(None);
/// What the helper saw of the draw's own state after the set-up: the current pass and the two stages' textures.
static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The draw's view of the set-up's results on `e`: the current pass, the two stages' textures and their caches' words
/// (the address modes), the render state cache's states 0 to 0xff and the land values.
fn own_view(e: &Engine, w: &World) -> Vec<u32> {
    let mut view = vec![capture::own_at::<u32>(e, CURRENT_PASS)];
    let cache = e.mem.u32(STATE_CACHE);
    view.extend((0..0x100).map(|k| capture::own_at::<u32>(e, cache + 0x120 + 8 * k)));
    view.extend((0..0x14).map(|k| capture::own_at::<u32>(e, 0x011f_d8f4 + 4 * k)));
    for stage in w.stages {
        view.push(capture::own_at::<u32>(e, stage + 8));
        let cache = e.mem.u32(stage + 0x10);
        view.extend((0..0x2e).map(|k| capture::own_at::<u32>(e, cache + 4 * k)));
    }
    view
}

/// The drawing helper's job: the packet adopted, the set-up run, the draw's view kept, the packet given back. The
/// world's words are at `p` (the set-up's address, the shader, the property, the rendering object, the pass, the two
/// stages); a stop is recorded at `p + 0x40` (1) instead of ending the run.
fn helper(e: &mut Engine, a: &[u32]) -> Ret {
    let p = a[0];
    let packet = HANDED
        .lock()
        .unwrap()
        .take()
        .expect("the packet handed over");
    assert!(capture::attach(packet).is_ok());
    let w = World {
        shader: e.mem.u32(p + 4),
        property: e.mem.u32(p + 8),
        rendering: e.mem.u32(p + 0xc),
        pass: e.mem.u32(p + 0x10),
        stages: [e.mem.u32(p + 0x14), e.mem.u32(p + 0x18)],
    };
    let address = e.mem.u32(p);
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.call(address, &args![w.shader, 0u32, w.property, w.rendering]);
    }));
    if out.is_err() {
        e.mem.set_u32(p + 0x40, 1);
        e.call_stack.clear();
    }
    *SEEN.lock().unwrap() = own_view(e, &w);
    *HANDED.lock().unwrap() = capture::detach(e);
    Ret::default()
}

/// The set-up on a real engine thread, the packet handed to it as the drawing helper gets it. Main, after the cut,
/// begins a pass of its own on the same stages (its current pass another, stage 0's texture its own). The helper's
/// set-up must leave main's current pass and stage alone and give the draw's own state what the serial order gives.
fn beside_main(setup: Setup, kind: u16) {
    let s = full_shape(kind, 0x7e00_006c);
    // The serial order: the set-up on main, no packet.
    let mut serial = Engine::new();
    let sw = world(&mut serial, s);
    serial.with_stack(4, |_, _| ());
    call_setup(&mut serial, setup, &sw);
    let serial_view = own_view(&serial, &sw);

    let mut e = Engine::new();
    let imports = [
        (0x00fd_f1d0, "GetCurrentThreadId"),
        (0x00fd_f1bc, "InterlockedCompareExchange"),
        (0x00fd_f104, "Sleep"),
        (CREATE, "CreateThread"),
        (WAIT, "WaitForMultipleObjects"),
    ]
    .map(|(slot, name)| Import {
        slot,
        dll: "KERNEL32.dll".into(),
        name: name.into(),
    });
    e.mem.map(0x00fd_f000, 0x1000);
    assert_eq!(e.register_imports(&imports), imports.len());
    e.register(HELPER, helper);
    let w = world(&mut e, s);
    e.start_real_clock();
    real_threads::start(&mut e).unwrap();
    let p = e.mem.alloc(0x48);
    for (k, word) in (0u32..).zip([
        setup.address(),
        w.shader,
        w.property,
        w.rendering,
        w.pass,
        w.stages[0],
        w.stages[1],
    ]) {
        e.mem.set_u32(p + 4 * k, word);
    }
    cut_for_setups(&mut e);
    *HANDED.lock().unwrap() = capture::detach(&e);
    // Main's own pass after the cut: another current pass, its own texture on stage 0.
    let mains = e.mem.alloc(0x60);
    e.mem.set_u32(CURRENT_PASS, mains);
    e.mem.set_u32(w.stages[0] + 8, 0x0bad_0008);
    let handle = e
        .call(CREATE, &args![0u32, 0u32, HELPER, p, 0u32, 0u32])
        .u32();
    assert_ne!(handle, 0);
    let handles = e.mem.alloc(4);
    e.mem.set_u32(handles, handle);
    assert_eq!(
        e.call(WAIT, &args![1u32, handles, 1u32, 60_000u32]).u32(),
        0
    );
    assert_eq!(
        e.mem.u32(p + 0x40),
        0,
        "{setup:?} {kind:#x}: the helper stopped"
    );
    assert_eq!(
        e.mem.u32(CURRENT_PASS),
        mains,
        "{setup:?} {kind:#x}: the helper wrote main's current pass"
    );
    assert_eq!(
        e.mem.u32(w.stages[0] + 8),
        0x0bad_0008,
        "{setup:?} {kind:#x}: the helper wrote main's stage texture"
    );
    let seen = std::mem::take(&mut *SEEN.lock().unwrap());
    assert_eq!(
        seen[0], w.pass,
        "{setup:?} {kind:#x}: the draw's current pass is not the type's"
    );
    assert_eq!(
        seen, serial_view,
        "{setup:?} {kind:#x}: the draw's own state is not the serial order's"
    );
    let packet = HANDED.lock().unwrap().take().expect("the packet back");
    assert!(capture::attach(packet).is_ok());
    let report = capture::end(&mut e);
    assert_eq!(report.misses, 0, "{report:?}");
    assert_eq!(
        e.mem.u32(CURRENT_PASS),
        mains,
        "main set its current pass after the cut: main's stays"
    );
}

/// nv-rs#811 on real threads, the types 4 and 5 (`00b7ad00`) and 0x250 and 0x251 (`00b7ce90`). One test: the
/// helper's hand-over slots are process-wide.
#[test]
fn the_setups_on_the_drawing_helper_leave_mains_pass_alone() {
    for setup in [Setup::Shadow, Setup::Special] {
        for kind in setup.kinds() {
            beside_main(setup, kind);
        }
    }
}
