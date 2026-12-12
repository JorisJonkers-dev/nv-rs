//! The shadow light shader's light rows (`00b7c850`, `00b7cb00`), which the per-geometry set-ups of the types 0xca and
//! 0xd1 call, on the drawing thread (nv-rs#812). The set-ups ran the translations by address, and they read the
//! rendered pass (`011f91e0`), the pixel entries and the light rows in guest memory: on the `nv-draw` helper that is
//! main's state, not the draw's, so the first posted frame of an interior read through main's pass (a stage-2 stub
//! address, `read of unmapped memory at 1c000000` in `00b7cb00`). Typed in the draw family, the rows read the pass,
//! its lights and the scene node through the value packet and write the rows, the entries' counts and the uploads as
//! the draw's own state.
//!
//! Three checks, no game files: the typed rows against the translations (Diff); the rows on the drawing side with the
//! packet scribbled (POISON) give what they give with no packet; and the rows on a real engine thread, the packet
//! handed to it as the drawing helper gets it, while main points its own rendered pass at a geometry whose shader
//! property is a stub address, as the extra passes do beside a posted draw.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{memory_digest_beside_stack, Case, Diff, Input};
use engine_core::typed::{leaf, OTHER_THREADS};
use engine_core::{entry, exe::Import, real_threads, Engine, Ret};
use engine_typed::draw::{self, capture, cut, setups, statics};
use engine_typed::shader;
use std::sync::Mutex;

const RENDERING_PASS: u32 = 0x011f_91e0;
const CURRENT_PASS: u32 = 0x0126_f74c;
const SCENE_NODES: u32 = 0x011f_91c8;
const PIXEL_ENTRIES: u32 = 0x011f_ec30;
const HDR_ON: u32 = 0x011f_941e;
const LIGHT_VECTORS: u32 = 0x011f_d9a8;
const COLOUR_ROWS: u32 = 0x011f_a0c0;
/// `D3DXVec3TransformCoord`'s import slot, behind the thunk `00ee6df8`.
const VEC3_TRANSFORM_COORD: u32 = 0x00fd_f414;
/// Stand-ins: the device's float vertex constants (slot 0x178) and the shader property's fade (slot 0x10c).
const DEVICE_CONSTANTS: u32 = 0x00ff_4000;
const PROPERTY_FADE: u32 = 0x00ff_4010;
/// Where the device stand-in folds what it is sent, so the uploads compare.
const MARK: u32 = 0x0300_0000;

fn ret(eax: u32) -> Ret {
    Ret {
        eax,
        ..Ret::default()
    }
}

/// The device's `SetVertexShaderConstantF(start, data, count)`: the register and the registers' words folded into
/// [`MARK`].
fn device_constants(e: &mut Engine, a: &[u32]) -> Ret {
    let mut h = e.mem.u32(MARK).wrapping_mul(31).wrapping_add(a[1]);
    for k in 0..a[3].min(16) * 4 {
        h = h
            .wrapping_mul(17)
            .wrapping_add(e.mem.u32(a[2].wrapping_add(4 * k)));
    }
    e.mem.set_u32(MARK, h);
    ret(0)
}

/// The property's fade (a float in `ST0`): its word +0x40, which the world sets.
fn property_fade(e: &mut Engine, a: &[u32]) -> Ret {
    Ret {
        st0: f64::from(f32::from_bits(e.mem.u32(a[0] + 0x40))),
        ..Ret::default()
    }
}

/// `D3DXVec3TransformCoord(out, v, m)` stood in: each coordinate plus the matrix's word of its row.
fn transform_coord(e: &mut Engine, a: &[u32]) -> Ret {
    for k in 0..3u32 {
        let v = f32::from_bits(e.mem.u32(a[1] + 4 * k));
        let m = f32::from_bits(e.mem.u32(a[2] + 0x10 * k));
        e.mem.set_u32(a[0] + 4 * k, (v + m).to_bits());
    }
    ret(a[0])
}

fn map_once(e: &mut Engine, page: u32, size: u32) {
    if !e.mem.is_mapped(page) {
        e.map(page, size);
    }
}

/// What a world was made with.
#[derive(Clone, Copy, Debug)]
struct Shape {
    lights: u8,
    hdr: bool,
    seventh_on: bool,
    with_object: bool,
    strength: u32,
}

/// The objects of a world.
#[derive(Clone, Copy)]
struct World {
    rendering: u32,
    node: u32,
    object: u32,
    matrix: u32,
}

/// An object whose vtable's every slot from 0 to 0x200 is `f`.
fn object_with(e: &mut Engine, size: u32, slot: u32, f: u32) -> u32 {
    let vt = e.mem.alloc(0x200);
    e.mem.set_u32(vt + slot, f);
    let o = e.mem.alloc(size);
    e.mem.set_u32(o, vt);
    o
}

/// The rendered pass with `shape.lights` lights (each a pass light with a scale and a light with a position, a
/// strength, a colour and a radius), its geometry's shader property answering a fade, the first scene node's camera
/// position, the current pass's device, the 22 pixel entries, the HDR switch and the exe's constants.
fn world(e: &mut Engine, s: Shape) -> World {
    map_once(e, 0x011f_4000, 0xd000);
    map_once(e, 0x0126_f000, 0x1000);
    map_once(e, 0x0101_2000, 0x1000);
    map_once(e, 0x0101_8000, 0x1000);
    map_once(e, 0x0105_0000, 0x1000);
    map_once(e, 0x010a_f000, 0x1000);
    map_once(e, MARK, 0x1000);
    e.mem.set_u64(0x0101_2070, 1.0f64.to_bits());
    e.mem.set_u32(0x0105_0c98, 9.0f32.to_bits());
    e.mem.set_u32(0x010a_f450, 99.0f32.to_bits());
    e.mem.set_u32(0x0101_8f5c, 30.0f32.to_bits());
    e.register(DEVICE_CONSTANTS, device_constants);
    e.register(PROPERTY_FADE, property_fade);
    e.register(VEC3_TRANSFORM_COORD, transform_coord);
    let device = object_with(e, 0x10, 0x178, DEVICE_CONSTANTS);
    let holder = e.mem.alloc(0x24);
    e.mem.set_u32(holder + 0x20, device);
    let pass = e.mem.alloc(0x60);
    e.mem.set_u32(pass + 0x5c, holder);
    e.mem.set_u32(CURRENT_PASS, pass);
    let property = object_with(e, 0x44, 0x10c, PROPERTY_FADE);
    e.mem.set_u32(property + 0x40, 0.625f32.to_bits());
    let geometry = e.mem.alloc(0xc0);
    e.mem.set_u32(geometry + 0xa8, property);
    let rendering = e.mem.alloc(0x10);
    e.mem.set_u32(rendering, geometry);
    e.mem.set_u8(rendering + 9, s.lights);
    let array = e.mem.alloc(4 * u32::from(s.lights).max(2));
    e.mem.set_u32(rendering + 0xc, array);
    for i in 0..u32::from(s.lights) {
        let light = e.mem.alloc(0x120);
        let data = e.mem.alloc(0x100);
        e.mem.set_u32(light + 0xd0, (0.5 + i as f32).to_bits());
        e.mem.set_u32(light + 0xf8, data);
        for k in 0..3u32 {
            e.mem
                .set_u32(data + 0x8c + 4 * k, (100.0 * i as f32 + k as f32).to_bits());
            e.mem
                .set_u32(data + 0xd4 + 4 * k, (0.25 * (k + 1) as f32).to_bits());
        }
        e.mem.set_u32(data + 0xc4, s.strength);
        e.mem.set_u32(data + 0xe0, (512.0 + i as f32).to_bits());
        e.mem.set_u32(array + 4 * i, light);
    }
    e.mem.set_u32(RENDERING_PASS, rendering);
    let node = e.mem.alloc(0x200);
    for k in 0..3u32 {
        e.mem
            .set_u32(node + 0x1e4 + 4 * k, (-1000.0 - k as f32).to_bits());
    }
    e.mem.set_u32(SCENE_NODES, node);
    for k in 0..22u32 {
        let entry = e.mem.alloc(0x30);
        e.mem.set_u8(entry + 8, u8::from(k != 7 || s.seventh_on));
        e.mem.set_u32(entry + 0x20, 0x5eed_0000 + k);
        e.mem.set_u32(PIXEL_ENTRIES + 4 * k, entry);
    }
    e.mem.set_u8(HDR_ON, u8::from(s.hdr));
    let object = if s.with_object {
        let o = e.mem.alloc(0x40);
        e.mem.set_u32(o + 0x38, 2048.0f32.to_bits());
        o
    } else {
        0
    };
    let matrix = e.mem.alloc(0x40);
    for k in 0..16u32 {
        e.mem.set_u32(matrix + 4 * k, (k as f32 * 0.5).to_bits());
    }
    World {
        rendering,
        node,
        object,
        matrix,
    }
}

/// The scale the set-ups hand over: the rendered geometry's world scale.
const SCALE: u32 = 0x3fc0_0000;

fn shape_of(c: &Case) -> Shape {
    Shape {
        lights: c.word(0) as u8,
        hdr: c.word(1) != 0,
        seventh_on: c.word(2) != 0,
        with_object: c.word(3) != 0,
        strength: c.word(4),
    }
}

const INPUTS: &[Input] = &[
    Input::Of(&[0, 1, 2, 3, 5]),
    Input::Of(&[0, 1]),
    Input::Of(&[0, 1]),
    Input::Of(&[0, 1]),
    Input::Of(&[0x3f00_0000, 0x4000_0000, 0x7fa0_0000]),
];

/// The typed light rows of type 0xca against the translation.
#[test]
fn light_rows_match_the_translation() {
    Diff::new(entry!(0x00b7_c850, setups::light_rows(u32, u32)))
        .family(&leaf::LEAVES)
        .family(&shader::SHADER)
        .family(&draw::DRAW)
        .control_words(&[OTHER_THREADS])
        .allow_nan_payloads()
        .inputs(INPUTS)
        .setup(|e, c| {
            let w = world(e, shape_of(c));
            vec![w.matrix, SCALE]
        })
        .run()
        .assert_same();
}

/// The typed light rows of type 0xd1 (with the far float) against the translation.
#[test]
fn light_rows_far_match_the_translation() {
    Diff::new(entry!(0x00b7_cb00, setups::light_rows_far(u32, u32, u32)))
        .family(&leaf::LEAVES)
        .family(&shader::SHADER)
        .family(&draw::DRAW)
        .control_words(&[OTHER_THREADS])
        .allow_nan_payloads()
        .inputs(INPUTS)
        .setup(|e, c| {
            let w = world(e, shape_of(c));
            vec![w.matrix, SCALE, w.object]
        })
        .run()
        .assert_same();
}

/// What the cut takes for the rows: the own state (the global blocks, the constant entries' words) and the pass's
/// lights; the scene node's camera position.
fn cut_for_rows(e: &mut Engine, w: &World) {
    assert!(capture::begin(e), "a packet was left open");
    for (lo, hi) in statics::GLOBAL_BLOCKS {
        capture::own(e, lo, 0, hi - lo);
    }
    statics::take_pass_state(e);
    cut::take_pass_lights(e, w.rendering);
    capture::take(e, w.node, 0x1e4, 0x1f0);
}

/// The rows called by address (as the set-ups reach them) on `e`: `00b7c850` or `00b7cb00`.
fn call_rows(e: &mut Engine, far: bool, w: &World) {
    if far {
        e.call(0x00b7_cb00, &args![w.matrix, SCALE, w.object]);
    } else {
        e.call(0x00b7_c850, &args![w.matrix, SCALE]);
    }
}

/// With the packet open and scribbled (POISON) the rows give what they give with no packet: every read of the pass,
/// its lights, the node and the own state goes through the packet, every write to the own state too.
#[test]
fn the_rows_read_and_write_through_the_packet() {
    for far in [false, true] {
        for lights in [1u8, 2, 3] {
            for scribble in [capture::SCRIBBLE, capture::SCRIBBLE_OTHER] {
                let s = Shape {
                    lights,
                    hdr: false,
                    seventh_on: true,
                    with_object: true,
                    strength: 0x3f00_0000,
                };
                let mut plain = Engine::new();
                let w = world(&mut plain, s);
                plain.with_stack(4, |_, _| ());
                call_rows(&mut plain, far, &w);
                let mut poisoned = Engine::new();
                let v = world(&mut poisoned, s);
                poisoned.with_stack(4, |_, _| ());
                cut_for_rows(&mut poisoned, &v);
                capture::poison(&mut poisoned, scribble);
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    call_rows(&mut poisoned, far, &v);
                }));
                let report = capture::end(&mut poisoned);
                if let Err(stop) = out {
                    let text = stop.downcast_ref::<String>().cloned().unwrap_or_default();
                    panic!("far {far}, {lights} lights: the rows read past the packet: {text}");
                }
                assert_eq!(
                    memory_digest_beside_stack(&plain),
                    memory_digest_beside_stack(&poisoned),
                    "far {far}, {lights} lights {scribble:#x}: the memory differs"
                );
                assert_eq!(
                    (report.misses, report.written),
                    (0, 0),
                    "far {far}, {lights} lights {scribble:#x}: {report:?}"
                );
                assert!(report.reads > 0);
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

/// The drawing helper's job: the packet adopted, the rows of `00b7cb00` drawn, the packet given back. A stop is
/// recorded at `p + 0x10` (1) instead of ending the run.
fn helper(e: &mut Engine, a: &[u32]) -> Ret {
    let p = a[0];
    let packet = HANDED
        .lock()
        .unwrap()
        .take()
        .expect("the packet handed over");
    assert!(capture::attach(packet).is_ok());
    let (matrix, object) = (e.mem.u32(p), e.mem.u32(p + 4));
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.call(0x00b7_cb00, &args![matrix, SCALE, object]);
    }));
    if out.is_err() {
        e.mem.set_u32(p + 0x10, 1);
        e.call_stack.clear();
    }
    *HANDED.lock().unwrap() = capture::detach(e);
    Ret::default()
}

/// nv-rs#812 on real threads: main cuts, hands the packet to a helper thread and draws its own secondary pass
/// meanwhile, its rendered pass pointing at a geometry whose shader property is a stage-2 stub address (`1c000000`, a
/// page never mapped). The helper's rows must read the draw's pass, not main's, and leave main's rows alone until the
/// join; after the join the rows are the serial order's.
#[test]
fn the_drawing_helper_reads_its_own_rendered_pass_beside_main() {
    let s = Shape {
        lights: 3,
        hdr: false,
        seventh_on: true,
        with_object: true,
        strength: 0x3f00_0000,
    };
    // The serial order: the rows drawn on main with the draw's pass.
    let mut serial = Engine::new();
    let sw = world(&mut serial, s);
    serial.with_stack(4, |_, _| ());
    call_rows(&mut serial, true, &sw);
    let serial_rows: Vec<u32> = (0..0x40)
        .map(|k| serial.mem.u32(LIGHT_VECTORS + 4 * k))
        .chain((0..0x10).map(|k| serial.mem.u32(COLOUR_ROWS + 4 * k)))
        .collect();
    let serial_mark = serial.mem.u32(MARK);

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
    let p = e.mem.alloc(0x20);
    e.mem.set_u32(p, w.matrix);
    e.mem.set_u32(p + 4, w.object);
    let rows_at_cut: Vec<u32> = (0..0x40)
        .map(|k| e.mem.u32(LIGHT_VECTORS + 4 * k))
        .collect();
    cut_for_rows(&mut e, &w);
    *HANDED.lock().unwrap() = capture::detach(&e);
    // Main's secondary pass, after the cut: its own rendered pass, on a geometry whose shader property is a stub.
    let stub_geometry = e.mem.alloc(0xc0);
    e.mem.set_u32(stub_geometry + 0xa8, 0x1c00_0000);
    let mains = e.mem.alloc(0x10);
    e.mem.set_u32(mains, stub_geometry);
    e.mem.set_u8(mains + 9, 2);
    e.mem.set_u32(mains + 0xc, 0);
    e.mem.set_u32(RENDERING_PASS, mains);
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
        e.mem.u32(p + 0x10),
        0,
        "the helper stopped: it read main's rendered pass"
    );
    let rows_before_join: Vec<u32> = (0..0x40)
        .map(|k| e.mem.u32(LIGHT_VECTORS + 4 * k))
        .collect();
    assert_eq!(
        rows_before_join, rows_at_cut,
        "the helper wrote main's light rows"
    );
    let packet = HANDED.lock().unwrap().take().expect("the packet back");
    assert!(capture::attach(packet).is_ok());
    let report = capture::end(&mut e);
    assert_eq!(report.misses, 0, "{report:?}");
    let rows: Vec<u32> = (0..0x40)
        .map(|k| e.mem.u32(LIGHT_VECTORS + 4 * k))
        .chain((0..0x10).map(|k| e.mem.u32(COLOUR_ROWS + 4 * k)))
        .collect();
    assert_eq!(rows, serial_rows, "the joined rows are the serial order's");
    assert_eq!(
        e.mem.u32(MARK),
        serial_mark,
        "the uploads are the serial order's"
    );
    assert_eq!(
        e.mem.u32(RENDERING_PASS),
        mains,
        "main wrote its rendered pass after the cut: main's stays"
    );
}
