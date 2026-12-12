// SPDX-License-Identifier: GPL-3.0-only
//! C++ exceptions on made-up code: functions assembled here as Visual C++ lays out an x86
//! function with a try block (the `fs:[0]` registration with the state word, the handler thunk
//! `mov eax, FuncInfo; jmp __CxxFrameHandler3`, the saved `esp` at `[ebp-0x10]`, funclets that
//! run with the frame's `ebp`), with their exception tables, from this source:
//!
//! ```c++
//! struct Err { int code; ~Err() { ++g_destroyed; } };
//! struct Guard { ~Guard() { ++g_unwound; } };
//! void G(int x) { if (x) throw Err{x}; }
//! int M(int x) { Guard g; G(x); return 2; }
//! int F(int x) { try { M(x); return 1; } catch (Err &e) { return e.code + 100; } }
//! // FR: F with `catch (Err &) { throw; }`; O: try { return FR(x); } catch (...) { return 7; }
//! ```

use super::*;
use crate::seh::chain_head;

const MAGIC: u32 = 0x1993_0522;

struct Asm {
    at: u32,
    code: Vec<u8>,
}

impl Asm {
    fn new(at: u32) -> Self {
        Asm {
            at,
            code: Vec::new(),
        }
    }
    fn b(&mut self, bytes: &[u8]) -> &mut Self {
        self.code.extend_from_slice(bytes);
        self
    }
    fn w(&mut self, v: u32) -> &mut Self {
        self.code.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn here(&self) -> u32 {
        self.at + self.code.len() as u32
    }
    /// `call`/`jmp` rel32 to `to`.
    fn rel(&mut self, op: u8, to: u32) -> &mut Self {
        let next = self.here() + 5;
        self.b(&[op]).w(to.wrapping_sub(next))
    }
    fn put(&self, e: &mut Engine) {
        e.mem.write(self.at, &self.code);
    }
}

fn words(e: &mut Engine, at: u32, w: &[u32]) {
    for (i, v) in w.iter().enumerate() {
        e.mem.set_u32(at + 4 * i as u32, *v);
    }
}

struct Img {
    r: u32,
}

impl Img {
    fn f(&self) -> u32 {
        self.r
    }
    fn o(&self) -> u32 {
        self.r + 0x600
    }
    fn unwound(&self, e: &Engine) -> u32 {
        e.mem.u32(self.r + 0x308)
    }
    fn destroyed(&self, e: &Engine) -> u32 {
        e.mem.u32(self.r + 0x30c)
    }
}

/// The prologue of a function with a registration (`handler`) and `locals` bytes, `esp` saved.
fn prologue(a: &mut Asm, handler: u32, locals: u8) {
    a.b(&[0x55, 0x8b, 0xec, 0x6a, 0xff, 0x68]).w(handler);
    a.b(&[0x64, 0xa1, 0, 0, 0, 0, 0x50]); // mov eax,fs:[0]; push eax
    a.b(&[0x64, 0x89, 0x25, 0, 0, 0, 0]); // mov fs:[0],esp
    a.b(&[0x83, 0xec, locals, 0x89, 0x65, 0xf0]); // sub esp,n; mov [ebp-0x10],esp
}

fn epilogue(a: &mut Asm) {
    a.b(&[0x8b, 0x4d, 0xf4, 0x64, 0x89, 0x0d, 0, 0, 0, 0]); // mov ecx,[ebp-0xc]; mov fs:[0],ecx
    a.b(&[0x8b, 0xe5, 0x5d, 0xc3]); // mov esp,ebp; pop ebp; ret
}

const STATE_0: [u8; 7] = [0xc7, 0x45, 0xfc, 0, 0, 0, 0];
const STATE_NONE: [u8; 7] = [0xc7, 0x45, 0xfc, 0xff, 0xff, 0xff, 0xff];

/// Builds the image; `catches` is the type F's handler catches, `rethrow` gives F the catch
/// block that throws again.
fn image(e: &mut Engine, catches: &str, rethrow: bool) -> Img {
    let r = e.mem.alloc(0x1000);
    let at = |o: u32| r + o;
    let (iat_fh, iat_throw) = (at(0x300), at(0x304));
    let (counter, destroyed) = (at(0x308), at(0x30c));
    let fh = bind_import(e, "VCRUNTIME140.dll", "__CxxFrameHandler3").0;
    let thr = bind_import(e, "VCRUNTIME140.dll", "_CxxThrowException").0;
    words(e, iat_fh, &[fh, thr, 0, 0]);
    let (f, catch_f, cont_f) = (at(0), at(0x80), at(0xa0));
    let (m, ua, g) = (at(0x100), at(0x180), at(0x200));
    let (h_f, h_m, stub, dtor) = (at(0x280), at(0x290), at(0x2a0), at(0x2c0));
    let (fi_f, fi_m, um_f, um_m, tm_f, ht_f) = (
        at(0x400),
        at(0x440),
        at(0x480),
        at(0x490),
        at(0x4a0),
        at(0x4c0),
    );
    let (td_err, td_handler, ti, cta, ct) = (at(0x500), at(0x520), at(0x540), at(0x560), at(0x570));

    // F
    let mut a = Asm::new(f);
    prologue(&mut a, h_f, 0x10);
    a.b(&STATE_0)
        .b(&[0xff, 0x75, 0x08])
        .rel(0xe8, m)
        .b(&[0x83, 0xc4, 0x04]);
    a.b(&STATE_NONE).b(&[0xb8, 1, 0, 0, 0]);
    let ret_f = a.here();
    epilogue(&mut a);
    a.put(e);
    let mut a = Asm::new(catch_f);
    if rethrow {
        a.b(&[0x6a, 0, 0x6a, 0, 0xff, 0x15]).w(iat_throw).b(&[0xcc]);
    } else {
        a.b(&[
            0x8b, 0x45, 0xec, 0x8b, 0x00, 0x83, 0xc0, 0x64, 0x89, 0x45, 0xe8,
        ]);
        a.b(&[0xb8]).w(cont_f).b(&[0xc3]);
    }
    a.put(e);
    let mut a = Asm::new(cont_f);
    a.b(&STATE_NONE).b(&[0x8b, 0x45, 0xe8]).rel(0xe9, ret_f);
    a.put(e);
    // M, its Guard's destructor as the unwind action
    let mut a = Asm::new(m);
    prologue(&mut a, h_m, 0x08);
    a.b(&STATE_0)
        .b(&[0xff, 0x75, 0x08])
        .rel(0xe8, g)
        .b(&[0x83, 0xc4, 0x04]);
    a.b(&STATE_NONE).b(&[0xb8, 2, 0, 0, 0]);
    epilogue(&mut a);
    a.put(e);
    Asm::new(ua).b(&[0xff, 0x05]).w(counter).b(&[0xc3]).put(e);
    // G: throw Err{x} (the object on G's stack)
    let mut a = Asm::new(g);
    a.b(&[0x8b, 0x44, 0x24, 0x04, 0x85, 0xc0, 0x75, 0x01, 0xc3]);
    a.b(&[0x50, 0x8b, 0xcc, 0x68])
        .w(ti)
        .b(&[0x51, 0xff, 0x15])
        .w(iat_throw);
    a.b(&[0xcc]);
    a.put(e);
    // The handler thunks and the import stub; Err's destructor.
    Asm::new(h_f).b(&[0xb8]).w(fi_f).rel(0xe9, stub).put(e);
    Asm::new(h_m).b(&[0xb8]).w(fi_m).rel(0xe9, stub).put(e);
    Asm::new(stub).b(&[0xff, 0x25]).w(iat_fh).put(e);
    Asm::new(dtor)
        .b(&[0xff, 0x05])
        .w(destroyed)
        .b(&[0xc3])
        .put(e);
    // The tables.
    // State 0 the try body, 1 the catch block.
    words(e, fi_f, &[MAGIC, 2, um_f, 1, tm_f, 0, 0, 0, 0]);
    words(e, um_f, &[u32::MAX, 0, u32::MAX, 0]);
    words(e, tm_f, &[0, 0, 1, 1, ht_f]);
    words(e, ht_f, &[8, td_handler, (-0x14i32) as u32, catch_f]);
    words(e, fi_m, &[MAGIC, 1, um_m, 0, 0, 0, 0, 0, 0]);
    words(e, um_m, &[u32::MAX, ua]);
    e.mem.write(td_err + 8, b".?AUErr@@\0");
    e.mem
        .write(td_handler + 8, format!("{catches}\0").as_bytes());
    words(e, ti, &[0, dtor, 0, cta]);
    words(e, cta, &[1, ct]);
    words(e, ct, &[0, td_err, 0, u32::MAX, 0, 4, 0]);

    // O: catch (...) around F
    let (o, catch_o, cont_o, h_o) = (at(0x600), at(0x680), at(0x6a0), at(0x6c0));
    let (fi_o, um_o, tm_o, ht_o) = (at(0x700), at(0x740), at(0x750), at(0x770));
    let mut a = Asm::new(o);
    prologue(&mut a, h_o, 0x10);
    a.b(&STATE_0)
        .b(&[0xff, 0x75, 0x08])
        .rel(0xe8, f)
        .b(&[0x83, 0xc4, 0x04]);
    a.b(&STATE_NONE);
    let ret_o = a.here();
    epilogue(&mut a);
    a.put(e);
    Asm::new(catch_o).b(&[0xb8]).w(cont_o).b(&[0xc3]).put(e);
    let mut a = Asm::new(cont_o);
    a.b(&STATE_NONE).b(&[0xb8, 7, 0, 0, 0]).rel(0xe9, ret_o);
    a.put(e);
    Asm::new(h_o).b(&[0xb8]).w(fi_o).rel(0xe9, stub).put(e);
    words(e, fi_o, &[MAGIC, 2, um_o, 1, tm_o, 0, 0, 0, 0]);
    words(e, um_o, &[u32::MAX, 0, u32::MAX, 0]);
    words(e, tm_o, &[0, 0, 1, 1, ht_o]);
    words(e, ht_o, &[0, 0, 0, catch_o]);
    Img { r }
}

fn engine() -> Engine {
    let mut e = Engine::new();
    state(&mut e).plugins.push(Plugin {
        file: "eh.dll".into(),
        ..Plugin::default()
    });
    e
}

/// The catch takes the exception by reference, the frame between is unwound (its Guard's
/// destructor runs once), the exception object is destroyed after the catch block, and the
/// function goes on where the catch block said, with its own frame.
#[test]
fn a_throw_is_caught_two_frames_up_and_the_frame_between_unwound() {
    let mut e = engine();
    let img = image(&mut e, ".?AUErr@@", false);
    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, img.f(), &[5]), Ok(105));
    assert_eq!((img.unwound(&e), img.destroyed(&e)), (1, 1));
    assert_eq!(chain_head(&mut e), head, "the registrations are gone");
    assert!(state(&mut e).eh.current.is_empty());

    assert_eq!(call_guest(&mut e, 0, img.f(), &[0]), Ok(1), "no throw");
    assert_eq!((img.unwound(&e), img.destroyed(&e)), (1, 1));
    // Again, the state of the frames as the first time.
    assert_eq!(call_guest(&mut e, 0, img.f(), &[9]), Ok(109));
    assert_eq!((img.unwound(&e), img.destroyed(&e)), (2, 2));
}

/// A catch of another type does not take it: the call stops at its boundary, named, and
/// nothing was unwound (as an exception nothing handles ends the process before unwinding).
#[test]
fn a_throw_nothing_catches_stops_the_call_with_its_type() {
    let mut e = engine();
    let img = image(&mut e, ".?AUOther@@", false);
    let r = call_guest(&mut e, 0, img.f(), &[5]);
    assert!(
        matches!(&r, Err(Stop::Thrown { name, .. }) if name == ".?AUErr@@"),
        "{r:?}"
    );
    assert_eq!((img.unwound(&e), img.destroyed(&e)), (0, 0));
    assert_eq!(
        r.unwrap_err().to_string(),
        "C++ exception .?AUErr@@ not caught"
    );

    // Through the guard: the plugin is marked failed with that line.
    let mut e = engine();
    let img = image(&mut e, ".?AUOther@@", false);
    assert_eq!(guarded(&mut e, 0, "Execute", img.f(), &[5]), None);
    let lines = reports(&mut e);
    assert_eq!(
        lines,
        ["eh.dll: Execute: C++ exception .?AUErr@@ not caught"],
        "{lines:?}"
    );
}

/// `throw;` in a catch block throws the same object on: the outer `catch (...)` takes it, and
/// it is destroyed once, after that catch.
#[test]
fn a_rethrow_goes_on_to_the_outer_catch() {
    let mut e = engine();
    let img = image(&mut e, ".?AUErr@@", true);
    assert_eq!(call_guest(&mut e, 0, img.o(), &[5]), Ok(7));
    assert_eq!((img.unwound(&e), img.destroyed(&e)), (1, 1));
    assert!(state(&mut e).eh.current.is_empty());

    // Without the outer catch the rethrow stops the call, the object not destroyed.
    let mut e = engine();
    let img = image(&mut e, ".?AUErr@@", true);
    let r = call_guest(&mut e, 0, img.f(), &[5]);
    assert!(matches!(&r, Err(Stop::Thrown { .. })), "{r:?}");
    assert_eq!(img.destroyed(&e), 0);
}

/// `throw;` with nothing being handled stops the call and says so.
#[test]
fn a_rethrow_outside_a_catch_stops_the_call() {
    let mut e = engine();
    let thr = bind_import(&mut e, "vcruntime140.dll", "_CxxThrowException").0;
    let code = e.mem.alloc(0x40);
    let slot = code + 0x20;
    e.mem.set_u32(slot, thr);
    let mut a = Asm::new(code);
    a.b(&[0x6a, 0, 0x6a, 0, 0xff, 0x15]).w(slot);
    a.put(&mut e);
    let r = call_guest(&mut e, 0, code, &[]);
    assert!(
        matches!(&r, Err(Stop::Missing(m)) if m.contains("throw; outside a catch")),
        "{r:?}"
    );
}

/// A throw inside a nested call (a host function, `_initterm`, calling plugin code back) is
/// caught by a `catch (...)` of the outer call: the frame in the nested call is unwound (its
/// Guard's destructor runs), the object destroyed once, and the outer function goes on at its
/// continuation.
#[test]
fn a_throw_in_a_nested_call_unwinds_it_and_is_caught_outside() {
    let mut e = engine();
    let img = image(&mut e, ".?AUErr@@", false);
    let at = |o: u32| img.r + o;
    let initterm = bind_import(&mut e, "api-ms-win-crt-runtime-l1-1-0.dll", "_initterm").0;
    let (iat, table, k) = (at(0x900), at(0x910), at(0x920));
    let (q, catch_q, cont_q, h_q) = (at(0x940), at(0x9c0), at(0x9d0), at(0x9f0));
    let (fi_q, um_q, tm_q, ht_q) = (at(0xa00), at(0xa40), at(0xa50), at(0xa70));
    let m = at(0x100);
    let stub = at(0x2a0);
    words(&mut e, iat, &[initterm]);
    words(&mut e, table, &[k]);
    // K, run by _initterm: M(5), which throws through G.
    let mut a = Asm::new(k);
    a.b(&[0x6a, 5]).rel(0xe8, m).b(&[0x83, 0xc4, 0x04, 0xc3]);
    a.put(&mut e);
    // Q: try { _initterm(table, table + 4); return 1; } catch (...) { return 7; }
    let mut a = Asm::new(q);
    prologue(&mut a, h_q, 0x10);
    a.b(&STATE_0).b(&[0x68]).w(table + 4).b(&[0x68]).w(table);
    a.b(&[0xff, 0x15]).w(iat).b(&[0x83, 0xc4, 0x08]);
    a.b(&STATE_NONE).b(&[0xb8, 1, 0, 0, 0]);
    let ret_q = a.here();
    epilogue(&mut a);
    a.put(&mut e);
    Asm::new(catch_q)
        .b(&[0xb8])
        .w(cont_q)
        .b(&[0xc3])
        .put(&mut e);
    let mut a = Asm::new(cont_q);
    a.b(&STATE_NONE).b(&[0xb8, 7, 0, 0, 0]).rel(0xe9, ret_q);
    a.put(&mut e);
    Asm::new(h_q).b(&[0xb8]).w(fi_q).rel(0xe9, stub).put(&mut e);
    words(&mut e, fi_q, &[MAGIC, 2, um_q, 1, tm_q, 0, 0, 0, 0]);
    words(&mut e, um_q, &[u32::MAX, 0, u32::MAX, 0]);
    words(&mut e, tm_q, &[0, 0, 1, 1, ht_q]);
    words(&mut e, ht_q, &[0, 0, 0, catch_q]);

    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, q, &[]), Ok(7));
    assert_eq!(
        (img.unwound(&e), img.destroyed(&e)),
        (1, 1),
        "the nested call's frame unwound"
    );
    assert_eq!(chain_head(&mut e), head);
    assert!(state(&mut e).eh.resume.is_none());
    assert!(state(&mut e).running.is_empty());
}
