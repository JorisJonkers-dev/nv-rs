//! Lighting 3.0's land values (`00bbde20`), which its geometry set-up of the pass types 0x1e0 and 0x1e1 calls by
//! address, on the drawing thread (nv-rs#811). The translation wrote group C's statics (`01200be8` to `01200c44`) in
//! guest memory and read the fog property there: on the `nv-draw` helper that is main's state, so it wrote main's land
//! constants and left the draw's own copy as it was at the cut. Typed in the draw family, it writes them as the draw's
//! own state and reads the fog through the packet.
//!
//! Three checks, no game files: the typed function against the translation (Diff); with the packet scribbled (POISON)
//! it gives what it gives with no packet; and on a real engine thread, the packet handed to it as the drawing helper
//! gets it, while main writes its own land constants.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{memory_digest_beside_stack, Case, Diff, Input};
use engine_core::typed::{leaf, OTHER_THREADS};
use engine_core::{entry, exe::Import, real_threads, Engine, Ret};
use engine_typed::draw::{self, capture, lighting30, statics};
use engine_typed::shader;
use std::sync::Mutex;

/// The fog index byte (`011f91c4`) and the shadow scene nodes (`011f91c8`), whose node's +0x134 is its fog property.
const FOG_INDEX: u32 = 0x011f_91c4;
const SCENE_NODES: u32 = 0x011f_91c8;
/// What the function writes: `01200be8` to `01200c48`.
const LAND: u32 = 0x0120_0be8;
const LAND_WORDS: u32 = 0x18;

fn map_once(e: &mut Engine, page: u32, size: u32) {
    if !e.mem.is_mapped(page) {
        e.map(page, size);
    }
}

#[derive(Clone, Copy, Debug)]
struct Shape {
    with_block: bool,
    flag: u32,
    near: u32,
    far: u32,
}

#[derive(Clone, Copy)]
struct World {
    property: u32,
    fog: u32,
}

/// A property whose +0xdc block holds eight words and three floats (the second a signalling NaN), a scene node whose
/// fog property has a colour, a near and far distance and a power.
fn world(e: &mut Engine, s: Shape) -> World {
    map_once(e, 0x011f_4000, 0xd000);
    // Group C's statics run to `01202168`, past the first block.
    map_once(e, 0x0120_1000, 0x2000);
    let property = e.mem.alloc(0xe0);
    if s.with_block {
        let block = e.mem.alloc(0x60);
        for k in 0..8u32 {
            e.mem.set_u32(block + 0xc + 4 * k, 0x5eed_0000 + k);
        }
        e.mem.set_u32(block + 0x4c, 0.5f32.to_bits());
        e.mem.set_u32(block + 0x50, 0x7fa0_0000);
        e.mem.set_u32(block + 0x54, 3.0f32.to_bits());
        e.mem.set_u32(property + 0xdc, block);
    }
    let fog = e.mem.alloc(0x70);
    for (k, value) in [0.25f32, 0.5, 0.75].iter().enumerate() {
        e.mem.set_u32(fog + 0x20 + 4 * k as u32, value.to_bits());
    }
    e.mem.set_u32(fog + 0x2c, s.near);
    e.mem.set_u32(fog + 0x30, s.far);
    e.mem.set_u32(fog + 0x60, 4.0f32.to_bits());
    let node = e.mem.alloc(0x140);
    e.mem.set_u32(node + 0x134, fog);
    e.mem.set_u8(FOG_INDEX, 1);
    e.mem.set_u32(SCENE_NODES + 4, node);
    // Something before: the clear and the copy must overwrite it.
    for k in 0..LAND_WORDS {
        e.mem.set_u32(LAND + 4 * k, 0x0bad_0000 + k);
    }
    World { property, fog }
}

fn shape_of(c: &Case) -> Shape {
    Shape {
        with_block: c.word(0) != 0,
        flag: c.word(1),
        near: c.word(2),
        far: c.word(3),
    }
}

const INPUTS: &[Input] = &[
    Input::Of(&[1, 0]),
    Input::Of(&[0x2010_0000, 0]),
    Input::Of(&[0, 0x42c8_0000, 0x7fc0_0000]),
    Input::Of(&[0, 0x4416_0000]),
];

/// The typed land values against the translation.
#[test]
fn land_lights_match_the_translation() {
    Diff::new(entry!(
        0x00bb_de20,
        lighting30::land_lights(Ptr<()>, u32, u32, u32)
    ))
    .family(&leaf::LEAVES)
    .family(&shader::SHADER)
    .family(&draw::DRAW)
    .control_words(&[OTHER_THREADS])
    .inputs(INPUTS)
    .setup(|e, c| {
        let s = shape_of(c);
        let w = world(e, s);
        vec![0, s.flag, w.property, 0]
    })
    .run()
    .assert_same();
}

/// What the cut takes: the own state (group C's statics among the global blocks), the fog index and the fog property's
/// values.
fn cut(e: &mut Engine, w: &World) {
    assert!(capture::begin(e), "a packet was left open");
    for (lo, hi) in statics::GLOBAL_BLOCKS {
        capture::own(e, lo, 0, hi - lo);
    }
    capture::take(e, FOG_INDEX, 0, 1);
    capture::take(e, w.fog, 0x20, 0x64);
}

const FULL: Shape = Shape {
    with_block: true,
    flag: 0x2010_0000,
    near: 0x42c8_0000,
    far: 0x4416_0000,
};

fn call(e: &mut Engine, w: &World) {
    e.call(0x00bb_de20, &args![0u32, FULL.flag, w.property, 0u32]);
}

/// With the packet open and scribbled (POISON) the function gives what it gives with no packet.
#[test]
fn the_land_lights_write_through_the_packet() {
    for scribble in [capture::SCRIBBLE, capture::SCRIBBLE_OTHER] {
        let mut plain = Engine::new();
        let w = world(&mut plain, FULL);
        plain.with_stack(4, |_, _| ());
        call(&mut plain, &w);
        let mut poisoned = Engine::new();
        let v = world(&mut poisoned, FULL);
        poisoned.with_stack(4, |_, _| ());
        cut(&mut poisoned, &v);
        capture::poison(&mut poisoned, scribble);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            call(&mut poisoned, &v);
        }));
        let report = capture::end(&mut poisoned);
        if let Err(stop) = out {
            let text = stop.downcast_ref::<String>().cloned().unwrap_or_default();
            panic!("the land values read past the packet: {text}");
        }
        assert_eq!(
            memory_digest_beside_stack(&plain),
            memory_digest_beside_stack(&poisoned),
            "{scribble:#x}: the memory differs"
        );
        assert_eq!((report.misses, report.written), (0, 0), "{report:?}");
    }
}

/// The cut owns what the function writes (else the checks above would compare guest writes with guest writes).
#[test]
fn the_cut_owns_the_land_constants() {
    let mut e = Engine::new();
    let w = world(&mut e, FULL);
    cut(&mut e, &w);
    assert!(capture::owns(&e, LAND, 4 * LAND_WORDS));
    capture::end(&mut e);
}

// ---- On a real thread, beside main ----

const CREATE: u32 = 0x00fd_f200;
const WAIT: u32 = 0x00fd_f204;
const HELPER: u32 = 0x0310_0000;

static HANDED: Mutex<Option<capture::Detached>> = Mutex::new(None);
static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The draw's view of the land constants.
fn own_view(e: &Engine) -> Vec<u32> {
    (0..LAND_WORDS)
        .map(|k| capture::own_at::<u32>(e, LAND + 4 * k))
        .collect()
}

/// The drawing helper's job: the packet adopted, the land values set, the draw's view kept, the packet given back. A
/// stop is recorded at `p + 4` (1).
fn helper(e: &mut Engine, a: &[u32]) -> Ret {
    let p = a[0];
    let packet = HANDED
        .lock()
        .unwrap()
        .take()
        .expect("the packet handed over");
    assert!(capture::attach(packet).is_ok());
    let property = e.mem.u32(p);
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.call(0x00bb_de20, &args![0u32, FULL.flag, property, 0u32]);
    }));
    if out.is_err() {
        e.mem.set_u32(p + 4, 1);
        e.call_stack.clear();
    }
    *SEEN.lock().unwrap() = own_view(e);
    *HANDED.lock().unwrap() = capture::detach(e);
    Ret::default()
}

/// nv-rs#811 on real threads: main cuts, hands the packet to a helper thread and writes its own land constants
/// meanwhile. The helper's land values must leave main's alone and give the draw's own copy the serial order's.
#[test]
fn the_land_lights_on_the_drawing_helper_leave_mains_constants_alone() {
    let mut serial = Engine::new();
    let sw = world(&mut serial, FULL);
    serial.with_stack(4, |_, _| ());
    call(&mut serial, &sw);
    let serial_view = own_view(&serial);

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
    let w = world(&mut e, FULL);
    e.start_real_clock();
    real_threads::start(&mut e).unwrap();
    let p = e.mem.alloc(0x10);
    e.mem.set_u32(p, w.property);
    cut(&mut e, &w);
    *HANDED.lock().unwrap() = capture::detach(&e);
    // Main's own lighting 3.0 pass after the cut writes its land constants.
    let mains: Vec<u32> = (0..LAND_WORDS).map(|k| 0x3a17_0000 + k).collect();
    for (k, word) in (0u32..).zip(&mains) {
        e.mem.set_u32(LAND + 4 * k, *word);
    }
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
    assert_eq!(e.mem.u32(p + 4), 0, "the helper stopped");
    let guest: Vec<u32> = (0..LAND_WORDS).map(|k| e.mem.u32(LAND + 4 * k)).collect();
    assert_eq!(guest, mains, "the helper wrote main's land constants");
    let seen = std::mem::take(&mut *SEEN.lock().unwrap());
    assert_eq!(
        seen, serial_view,
        "the draw's own land constants are not the serial order's"
    );
    let packet = HANDED.lock().unwrap().take().expect("the packet back");
    assert!(capture::attach(packet).is_ok());
    let report = capture::end(&mut e);
    assert_eq!(report.misses, 0, "{report:?}");
}
