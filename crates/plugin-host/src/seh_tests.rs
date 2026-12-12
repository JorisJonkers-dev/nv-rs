// SPDX-License-Identifier: GPL-3.0-only
//! Structured exceptions on made-up code: functions assembled here as Visual C++ lays out an x86
//! function with `__try` (the `_except_handler4` frame: saved `esp`, exception pointers, the
//! registration, the scope table encoded with the cookie, the try level; filters and `__finally`
//! blocks that run with the frame's `ebp`), from this source:
//!
//! ```c++
//! int S(int (*body)()) {
//!     int r;
//!     __try {                        // level 0
//!         __try { r = body(); }      // level 1
//!         __finally { ++g_finally; }
//!     } __except (g_code = GetExceptionCode(), g_filter) { r = 42; }
//!     return r;
//! }
//! ```

use super::*;
use crate::seh::chain_head;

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

const COOKIE: u32 = 0xbb40_e64e;
const NO_GS: u32 = 0xffff_fffe;

/// The made-up plugin's addresses.
struct Img {
    r: u32,
}

impl Img {
    fn at(&self, o: u32) -> u32 {
        self.r + o
    }
    fn s(&self) -> u32 {
        self.at(0)
    }
    /// The globals: `__finally` runs, the code a filter saw, what the filter answers, the cookie
    /// checks, a nested function's `__finally` runs.
    fn finally(&self, e: &Engine) -> u32 {
        e.mem.u32(self.at(0x800))
    }
    fn code(&self, e: &Engine) -> u32 {
        e.mem.u32(self.at(0x804))
    }
    fn set_filter(&self, e: &mut Engine, v: i32) {
        e.mem.set_u32(self.at(0x808), v as u32);
    }
    fn checks(&self, e: &Engine) -> u32 {
        e.mem.u32(self.at(0x80c))
    }
    fn nested_finally(&self, e: &Engine) -> u32 {
        e.mem.u32(self.at(0x810))
    }
}

/// An `_except_handler4` frame's prologue: `ebp`, try level -2, the encoded scope table, the
/// handler, the registration linked, `esp` saved.
fn prologue(a: &mut Asm, table: u32, handler: u32) {
    a.b(&[0x55, 0x8b, 0xec, 0x6a, 0xfe, 0x68]).w(table ^ COOKIE);
    a.b(&[0x68]).w(handler);
    a.b(&[0x64, 0xff, 0x35, 0, 0, 0, 0]); // push fs:[0]
    a.b(&[0x83, 0xec, 0x08]); // sub esp, 8 (exception pointers, saved esp)
    a.b(&[0x8d, 0x45, 0xf0, 0x64, 0xa3, 0, 0, 0, 0]); // lea eax,[ebp-0x10]; mov fs:[0],eax
    a.b(&[0x89, 0x65, 0xe8]); // mov [ebp-0x18], esp
}

fn level(a: &mut Asm, l: u32) {
    a.b(&[0xc7, 0x45, 0xfc]).w(l);
}

/// Unlinks the registration and returns `eax`.
fn epilogue(a: &mut Asm) {
    a.b(&[0x8b, 0x4d, 0xf0, 0x64, 0x89, 0x0d, 0, 0, 0, 0]);
    a.b(&[0x8b, 0xe5, 0x5d, 0xc3]);
}

fn image(e: &mut Engine) -> Img {
    let r = e.mem.alloc(0x1000);
    let img = Img { r };
    let at = |o: u32| r + o;
    let common = bind_import(e, "VCRUNTIME140.dll", "_except_handler4_common").0;
    let unwind4 = bind_import(e, "VCRUNTIME140.dll", "_local_unwind4").0;
    let (iat_common, iat_unwind4, cookie) = (at(0x700), at(0x704), at(0x708));
    words(e, iat_common, &[common, unwind4, COOKIE]);
    let (s, handler, check, filter, fin, except) =
        (at(0), at(0x100), at(0x140), at(0x160), at(0x190), at(0x1a0));
    let table = at(0x600);
    // S
    let mut a = Asm::new(s);
    prologue(&mut a, table, handler);
    level(&mut a, 0);
    level(&mut a, 1);
    a.b(&[0xff, 0x55, 0x08, 0x8b, 0xf0]); // call [ebp+8]; mov esi, eax
                                          // Leaving the inner __try: _local_unwind4(&cookie, node, 0) runs the __finally.
    a.b(&[0x6a, 0x00, 0x8d, 0x45, 0xf0, 0x50, 0x68]).w(cookie);
    a.b(&[0xff, 0x15]).w(iat_unwind4).b(&[0x83, 0xc4, 0x0c]);
    level(&mut a, NO_GS);
    a.b(&[0x8b, 0xc6]); // mov eax, esi
    let ret = a.here();
    epilogue(&mut a);
    a.put(e);
    // The __except block: esp from the frame, r = 42.
    let mut a = Asm::new(except);
    a.b(&[0x8b, 0x65, 0xe8]);
    level(&mut a, NO_GS);
    a.b(&[0xb8, 42, 0, 0, 0]).rel(0xe9, ret);
    a.put(e);
    // _except_handler4: _except_handler4_common(&cookie, check, rec, node, ctx, dc).
    let mut a = Asm::new(handler);
    for _ in 0..4 {
        a.b(&[0xff, 0x74, 0x24, 0x10]);
    }
    a.b(&[0x68]).w(check).b(&[0x68]).w(cookie);
    a.b(&[0xff, 0x15])
        .w(iat_common)
        .b(&[0x83, 0xc4, 0x18, 0xc3]);
    a.put(e);
    // __security_check_cookie(ecx): counts its calls.
    Asm::new(check)
        .b(&[0xff, 0x05])
        .w(at(0x80c))
        .b(&[0xc3])
        .put(e);
    // The filter: g_code = GetExceptionCode(); return g_filter.
    let mut a = Asm::new(filter);
    a.b(&[0x8b, 0x45, 0xec, 0x8b, 0x00, 0x8b, 0x00]);
    a.b(&[0xa3]).w(at(0x804)).b(&[0xa1]).w(at(0x808)).b(&[0xc3]);
    a.put(e);
    Asm::new(fin)
        .b(&[0xff, 0x05])
        .w(at(0x800))
        .b(&[0xc3])
        .put(e);
    // The scope table: no GS cookie, the EH cookie the saved ebp; level 0 the __except, level 1
    // the __finally.
    words(
        e,
        table,
        &[NO_GS, 0, 0, 0, NO_GS, filter, except, 0, 0, fin],
    );
    img.set_filter(e, 1);
    img
}

fn engine() -> Engine {
    let mut e = Engine::new();
    state(&mut e).plugins.push(Plugin {
        file: "seh.dll".into(),
        ..Plugin::default()
    });
    e
}

/// A body at `at`: its code.
fn body(e: &mut Engine, at: u32, code: &[u8]) -> u32 {
    e.mem.write(at, code);
    at
}

/// No exception: the `__finally` runs once as the `__try` is left, the frame's cookies are not
/// checked (no handler ran), the chain is as before.
#[test]
fn without_an_exception_the_finally_runs_on_the_way_out() {
    let mut e = engine();
    let img = image(&mut e);
    let ok = body(&mut e, img.at(0x200), &[0xb8, 5, 0, 0, 0, 0xc3]);
    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, img.s(), &[ok]), Ok(5));
    assert_eq!((img.finally(&e), img.checks(&e)), (1, 0));
    assert_eq!(chain_head(&mut e), head);
}

/// An unmapped read in the `__try` is an access violation: the filter sees its code, the
/// `__finally` inside runs before the `__except` block, which goes on with the frame's own
/// stack; the cookies are checked.
#[test]
fn a_fault_goes_to_the_except_block_after_the_finally() {
    let mut e = engine();
    let img = image(&mut e);
    // mov eax, [0x10]; ret
    let bad = body(&mut e, img.at(0x200), &[0xa1, 0x10, 0, 0, 0, 0xc3]);
    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, img.s(), &[bad]), Ok(42));
    assert_eq!(img.code(&e), seh::ACCESS_VIOLATION);
    assert_eq!(img.finally(&e), 1);
    assert!(img.checks(&e) >= 2, "the EH cookie checked");
    assert_eq!(chain_head(&mut e), head);
    assert!(state(&mut e).eh.resume.is_none());

    // A divide by zero: its own code.
    let mut e = engine();
    let img = image(&mut e);
    // xor ecx, ecx; xor edx, edx; div ecx
    let div = body(
        &mut e,
        img.at(0x200),
        &[0x31, 0xc9, 0x31, 0xd2, 0xf7, 0xf1, 0xc3],
    );
    assert_eq!(call_guest(&mut e, 0, img.s(), &[div]), Ok(42));
    assert_eq!(img.code(&e), seh::INT_DIVIDE_BY_ZERO);
}

/// A filter that answers "continue execution": `RaiseException` returns and the body goes on;
/// one that answers "continue search" with nothing else: the call stops with the raise, and the
/// fault stops as a fault, nothing unwound.
#[test]
fn continue_execution_and_continue_search() {
    let mut e = engine();
    let img = image(&mut e);
    let raise = bind_import(&mut e, "KERNEL32.dll", "RaiseException").0;
    let slot = img.at(0x710);
    e.mem.set_u32(slot, raise);
    // RaiseException(0xE0000001, 0, 0, NULL); return 6.
    let mut a = Asm::new(img.at(0x200));
    a.b(&[0x6a, 0, 0x6a, 0, 0x6a, 0, 0x68]).w(0xe000_0001);
    a.b(&[0xff, 0x15]).w(slot).b(&[0xb8, 6, 0, 0, 0, 0xc3]);
    a.put(&mut e);
    img.set_filter(&mut e, -1);
    assert_eq!(call_guest(&mut e, 0, img.s(), &[img.at(0x200)]), Ok(6));
    assert_eq!((img.code(&e), img.finally(&e)), (0xe000_0001, 1));

    img.set_filter(&mut e, 0);
    let r = call_guest(&mut e, 0, img.s(), &[img.at(0x200)]);
    assert!(
        matches!(
            r,
            Err(Stop::Raised {
                code: 0xe000_0001,
                ..
            })
        ),
        "{r:?}"
    );
    assert_eq!(img.finally(&e), 1, "nothing unwound");

    let bad = body(&mut e, img.at(0x280), &[0xa1, 0x10, 0, 0, 0, 0xc3]);
    let r = call_guest(&mut e, 0, img.s(), &[bad]);
    assert!(
        matches!(
            r,
            Err(Stop::FaultAt {
                addr: 0x10,
                write: false,
                ..
            })
        ),
        "{r:?}"
    );
}

/// A fault in a nested call (a host function, `_initterm`, calling plugin code back) is taken by
/// the outer call's `__except`: the nested call's own `__try`/`__finally` frame is unwound (its
/// `__finally` runs), then the outer one's, and the outer call goes on.
#[test]
fn a_fault_in_a_nested_call_unwinds_it_and_is_handled_outside() {
    let mut e = engine();
    let img = image(&mut e);
    let initterm = bind_import(&mut e, "api-ms-win-crt-runtime-l1-1-0.dll", "_initterm").0;
    let (iat, table, k, t) = (img.at(0x714), img.at(0x720), img.at(0x300), img.at(0x340));
    let (t_table, t_fin) = (img.at(0x640), img.at(0x3c0));
    words(&mut e, iat, &[initterm]);
    words(&mut e, table, &[t]);
    // K: _initterm(table, table + 4); return 5.
    let mut a = Asm::new(k);
    a.b(&[0x68]).w(table + 4).b(&[0x68]).w(table);
    a.b(&[0xff, 0x15])
        .w(iat)
        .b(&[0x83, 0xc4, 0x08, 0xb8, 5, 0, 0, 0, 0xc3]);
    a.put(&mut e);
    // T: __try { *(int *)0x10; } __finally { ++g_nested; }
    let mut a = Asm::new(t);
    prologue(&mut a, t_table, img.at(0x100));
    level(&mut a, 0);
    a.b(&[0xa1, 0x10, 0, 0, 0]);
    level(&mut a, NO_GS);
    epilogue(&mut a);
    a.put(&mut e);
    Asm::new(t_fin)
        .b(&[0xff, 0x05])
        .w(img.at(0x810))
        .b(&[0xc3])
        .put(&mut e);
    words(&mut e, t_table, &[NO_GS, 0, 0, 0, NO_GS, 0, t_fin]);

    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, img.s(), &[k]), Ok(42));
    assert_eq!((img.nested_finally(&e), img.finally(&e)), (1, 1));
    assert_eq!(img.code(&e), seh::ACCESS_VIOLATION);
    assert_eq!(chain_head(&mut e), head);
    assert!(state(&mut e).eh.resume.is_none());
    assert!(state(&mut e).running.is_empty());
}

/// A plugin's own frame handler, as a linked-in C++ runtime's works: it unwinds with
/// `RtlUnwind` and moves its stack into its frame to go on there. The interpreter sees the
/// handler's code leave its call, and the raising call takes it up with every register.
#[test]
fn a_plugins_own_handler_unwinds_and_goes_on_in_its_frame() {
    let mut e = engine();
    let r = e.mem.alloc(0x400);
    let at = |o: u32| r + o;
    let raise = bind_import(&mut e, "KERNEL32.dll", "RaiseException").0;
    let rtl_unwind = bind_import(&mut e, "KERNEL32.dll", "RtlUnwind").0;
    let (iat_raise, iat_unwind) = (at(0x300), at(0x304));
    words(&mut e, iat_raise, &[raise, rtl_unwind]);
    let (u, h, cont) = (at(0), at(0x80), at(0x100));
    // U: push ebp; mov ebp,esp; push H; push fs:[0]; mov fs:[0],esp; sub esp,4;
    //    mov [ebp-0xc],esp; RaiseException(0xE0000002, NONCONTINUABLE, 0, NULL); ud2
    let mut a = Asm::new(u);
    a.b(&[0x55, 0x8b, 0xec, 0x68]).w(h);
    a.b(&[0x64, 0xff, 0x35, 0, 0, 0, 0, 0x64, 0x89, 0x25, 0, 0, 0, 0]);
    a.b(&[0x83, 0xec, 0x04, 0x89, 0x65, 0xf4]);
    a.b(&[0x6a, 0, 0x6a, 0, 0x6a, 1, 0x68]).w(0xe000_0002);
    a.b(&[0xff, 0x15]).w(iat_raise).b(&[0x0f, 0x0b]);
    a.put(&mut e);
    // cont: mov eax, 77 + ebx; unlink; return.
    let mut a = Asm::new(cont);
    a.b(&[0xb8, 77, 0, 0, 0, 0x01, 0xd8]);
    a.b(&[0x8b, 0x4d, 0xf8, 0x64, 0x89, 0x0d, 0, 0, 0, 0]);
    a.b(&[0x8b, 0xe5, 0x5d, 0xc3]);
    a.put(&mut e);
    // H(rec, node, ctx, dc): unwinding: continue search. Else RtlUnwind(node, 0, rec, 0),
    // ebx = 3, ebp = node + 8, esp = [ebp - 0xc], jmp cont.
    let mut a = Asm::new(h);
    a.b(&[0x8b, 0x44, 0x24, 0x04, 0xf6, 0x40, 0x04, 0x06, 0x74, 0x06]);
    a.b(&[0xb8, 1, 0, 0, 0, 0xc3]);
    a.b(&[
        0x6a, 0x00, 0xff, 0x74, 0x24, 0x08, 0x6a, 0x00, 0xff, 0x74, 0x24, 0x14,
    ]);
    a.b(&[0xff, 0x15]).w(iat_unwind);
    a.b(&[0xbb, 3, 0, 0, 0]);
    a.b(&[0x8b, 0x44, 0x24, 0x08, 0x8d, 0x68, 0x08, 0x8b, 0x65, 0xf4]);
    a.rel(0xe9, cont);
    a.put(&mut e);

    let head = chain_head(&mut e);
    assert_eq!(call_guest(&mut e, 0, u, &[]), Ok(80));
    assert_eq!(chain_head(&mut e), head);
    assert!(state(&mut e).eh.resume.is_none());
}
