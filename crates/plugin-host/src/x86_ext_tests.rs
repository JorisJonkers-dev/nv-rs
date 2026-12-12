// SPDX-License-Identifier: GPL-3.0-only
//! The instructions of `x86_ext` on synthetic code, the expected values from the Intel manual's
//! definitions.

use super::*;

struct NoHost;
impl Bridge for NoHost {
    fn at(&mut self, _: &mut Engine, _: &mut Cpu, _: u32) -> Option<R<()>> {
        None
    }
}

/// Runs `code` with `data` at the returned address; `setup` gets the CPU and that address.
fn run(code: &[u8], data: &[u8], setup: impl FnOnce(&mut Cpu, u32)) -> (Engine, Cpu, R<()>, u32) {
    let mut e = Engine::new();
    let at = e.mem.alloc(0x3000);
    e.mem.write(at, code);
    e.mem.write(at + 0x1000, data);
    let mut cpu = Cpu::default();
    cpu.r[ESP] = at + 0x2ff0;
    cpu.eip = at;
    setup(&mut cpu, at + 0x1000);
    let end = at + code.len() as u32;
    let r = cpu.run(&mut e, &mut NoHost, end, 1000);
    (e, cpu, r, at + 0x1000)
}

/// `lock cmpxchg [esi], ecx`: equal, the new value stored and ZF set; different, the memory
/// value loaded into eax and ZF clear.
#[test]
fn lock_cmpxchg_succeeds_and_fails() {
    let code = [0xf0, 0x0f, 0xb1, 0x0e];
    let (e, c, r, d) = run(&code, &5u32.to_le_bytes(), |c, d| {
        c.r[ESI] = d;
        c.r[EAX] = 5;
        c.r[ECX] = 9;
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(c.zf);
    assert_eq!((e.mem.u32(d), c.r[EAX]), (9, 5));

    let (e, c, r, d) = run(&code, &7u32.to_le_bytes(), |c, d| {
        c.r[ESI] = d;
        c.r[EAX] = 5;
        c.r[ECX] = 9;
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(!c.zf);
    assert!(c.cf, "5 - 7 borrows, as cmp");
    assert_eq!((e.mem.u32(d), c.r[EAX]), (7, 7));
}

/// `lock xadd [esi], eax` (InterlockedIncrement's form): the old value back, the sum stored.
#[test]
fn lock_xadd_returns_the_old_value() {
    let code = [0xf0, 0x0f, 0xc1, 0x06];
    let (e, c, r, d) = run(&code, &41u32.to_le_bytes(), |c, d| {
        c.r[ESI] = d;
        c.r[EAX] = 1;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((e.mem.u32(d), c.r[EAX]), (42, 41));
}

/// `cmpxchg8b [esi]`: the quadword swapped on a match, loaded on a mismatch.
#[test]
fn cmpxchg8b_swaps_or_loads_the_quadword() {
    let code = [0xf0, 0x0f, 0xc7, 0x0e];
    let q = 0x1111_2222_3333_4444u64.to_le_bytes();
    let (e, c, r, d) = run(&code, &q, |c, d| {
        c.r[ESI] = d;
        c.r[EDX] = 0x1111_2222;
        c.r[EAX] = 0x3333_4444;
        c.r[ECX] = 0xaaaa_bbbb;
        c.r[EBX] = 0xcccc_dddd;
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(c.zf);
    assert_eq!((e.mem.u32(d), e.mem.u32(d + 4)), (0xcccc_dddd, 0xaaaa_bbbb));

    let (_, c, r, _) = run(&code, &q, |c, d| {
        c.r[ESI] = d;
        c.r[EDX] = 0;
        c.r[EAX] = 0;
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(!c.zf);
    assert_eq!((c.r[EDX], c.r[EAX]), (0x1111_2222, 0x3333_4444));
}

/// `bt`, `bts`, `btr`, `btc` with a register and with an immediate; a register offset past the
/// word reaches the next word in memory, a negative one the word before.
#[test]
fn bit_tests_set_the_carry_and_change_the_bit() {
    let code = [
        0x0f, 0xab, 0xc8, // bts eax, ecx
        0x0f, 0xba, 0xf2, 0x03, // btr edx, 3
        0x0f, 0xba, 0xfb, 0x00, // btc ebx, 0
        0x0f, 0xa3, 0xc8, // bt eax, ecx
    ];
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[ECX] = 36; // 36 mod 32 = bit 4
        c.r[EDX] = 0b1000;
        c.r[EBX] = 1;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EAX], c.r[EDX], c.r[EBX]), (0x10, 0, 0));
    assert!(c.cf, "bt reads the bit bts set");

    // bts [esi], ecx with ecx = 40: the word after, bit 8; with ecx = -1: the word before, bit 31.
    let code = [0x0f, 0xab, 0x0e];
    let (e, _, r, d) = run(&code, &[0; 16], |c, d| {
        c.r[ESI] = d + 4;
        c.r[ECX] = 40;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d + 8), 0x100);
    let (e, _, r, d) = run(&code, &[0; 16], |c, d| {
        c.r[ESI] = d + 4;
        c.r[ECX] = u32::MAX;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d), 0x8000_0000);
}

/// `bsf` and `bsr` find the lowest and highest set bit; a zero source sets ZF and leaves the
/// destination.
#[test]
fn bit_scans_find_the_ends() {
    let code = [0x0f, 0xbc, 0xc1, 0x0f, 0xbd, 0xd1]; // bsf eax, ecx ; bsr edx, ecx
    let (_, c, r, _) = run(&code, &[], |c, _| c.r[ECX] = 0x0010_0100);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EAX], c.r[EDX]), (8, 20));
    assert!(!c.zf);
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[ECX] = 0;
        c.r[EAX] = 77;
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(c.zf);
    assert_eq!(c.r[EAX], 77);
}

/// `shld` and `shrd`, as a 64-bit shift compiles (`_allshl`, `_aullshr`).
#[test]
fn double_shifts_move_bits_between_registers() {
    // shld edx, eax, 4 ; shl eax, 4
    let code = [0x0f, 0xa4, 0xc2, 0x04, 0xc1, 0xe0, 0x04];
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[EDX] = 0x0123_4567;
        c.r[EAX] = 0x89ab_cdef;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EDX], c.r[EAX]), (0x1234_5678, 0x9abc_def0));
    // shrd eax, edx, cl ; shr edx, cl  with cl = 8
    let code = [0x0f, 0xad, 0xd0, 0xd3, 0xea];
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[EDX] = 0x0123_4567;
        c.r[EAX] = 0x89ab_cdef;
        c.r[ECX] = 8;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EDX], c.r[EAX]), (0x0001_2345, 0x6789_abcd));
    assert!(!c.cf, "the last bit out of shr edx: bit 7 of 0x67, clear");
}

/// `rcl` and `rcr` rotate through the carry: a 33-bit (or 9-bit) rotate.
#[test]
fn rotates_through_carry() {
    // stc ; rcl eax, 1 ; rcr bl, 2
    let code = [0xf9, 0xd1, 0xd0, 0xc0, 0xdb, 0x02];
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[EAX] = 0x8000_0001;
        c.r[EBX] = 0x03;
    });
    assert!(r.is_ok(), "{r:?}");
    // rcl: 1 in from the carry, the top bit out to it; OF = new top XOR CF = 0 XOR 1.
    assert_eq!(c.r[EAX], 0x0000_0003);
    // rcr bl, 2 with CF = 1: 9-bit value 1_0000_0011 rotated right twice: bl = 1100_0000, CF = 1.
    assert_eq!(c.r[EBX] & 0xff, 0xc0);
    assert!(c.cf);
    // A count of 9 on a byte rotates all the way round: nothing changes.
    let code = [0xc0, 0xd3, 0x09]; // rcl bl, 9
    let (_, c, r, _) = run(&code, &[], |c, _| c.r[EBX] = 0x5a);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[EBX], 0x5a);
}

/// Byte and word `mul`, `imul`, `div` and `idiv`; a quotient too big stops with a divide error.
#[test]
fn byte_and_word_multiply_and_divide() {
    // mul cl (byte): ax = al * cl
    let (_, c, r, _) = run(&[0xf6, 0xe1], &[], |c, _| {
        c.r[EAX] = 0xffff_ff10;
        c.r[ECX] = 0x20;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[EAX], 0xffff_0200);
    assert!(c.cf && c.of);
    // imul cx (word): dx:ax = ax * cx, signed: -2 * 3 = -6
    let (_, c, r, _) = run(&[0x66, 0xf7, 0xe9], &[], |c, _| {
        c.r[EAX] = 0x1234_fffe;
        c.r[ECX] = 3;
        c.r[EDX] = 0xabcd_0000;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EAX], c.r[EDX]), (0x1234_fffa, 0xabcd_ffff));
    assert!(!c.cf);
    // div cx (word): dx:ax = 0x0001_0005 / 0x10
    let (_, c, r, _) = run(&[0x66, 0xf7, 0xf1], &[], |c, _| {
        c.r[EDX] = 1;
        c.r[EAX] = 5;
        c.r[ECX] = 0x10;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EAX] & 0xffff, c.r[EDX] & 0xffff), (0x1000, 5));
    // idiv cl (byte): ax = -7 / 2 = -3 rem -1
    let (_, c, r, _) = run(&[0xf6, 0xf9], &[], |c, _| {
        c.r[EAX] = 0xfff9;
        c.r[ECX] = 2;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[EAX] & 0xffff, 0xfffd);
    // div cl with ax = 0x1000, cl = 2: the quotient does not fit a byte.
    let (_, _, r, _) = run(&[0xf6, 0xf1], &[], |c, _| {
        c.r[EAX] = 0x1000;
        c.r[ECX] = 2;
    });
    assert!(matches!(r, Err(Stop::Divide { .. })), "{r:?}");
}

/// With the operand-size prefix, `cwd` and `xchg` touch only the low words.
#[test]
fn word_cwd_and_xchg() {
    let code = [0x66, 0x99, 0x66, 0x93]; // cwd ; xchg ax, bx
    let (_, c, r, _) = run(&code, &[], |c, _| {
        c.r[EAX] = 0x1111_8000;
        c.r[EDX] = 0x2222_0000;
        c.r[EBX] = 0x3333_4444;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[EDX], 0x2222_ffff);
    assert_eq!((c.r[EAX], c.r[EBX]), (0x1111_4444, 0x3333_8000));
}

/// `pushfd`/`popfd` carry the flags and the ID bit a `cpuid` check toggles; `lahf`/`sahf` and
/// the carry instructions.
#[test]
fn flag_moves_and_the_cpuid_check() {
    // pushfd ; pop eax ; mov ecx, eax ; xor eax, 0x200000 ; push eax ; popfd ; pushfd ; pop eax
    let code = [
        0x9c, 0x58, 0x89, 0xc1, 0x35, 0x00, 0x00, 0x20, 0x00, 0x50, 0x9d, 0x9c, 0x58,
    ];
    let (_, c, r, _) = run(&code, &[], |_, _| {});
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[ECX], 2, "bit 1 always set");
    assert_eq!(
        c.r[EAX] ^ c.r[ECX],
        1 << 21,
        "the ID bit stays toggled: cpuid is there"
    );

    // stc ; cmc ; cmc ; lahf ; clc ; sahf
    let code = [0xf9, 0xf5, 0xf5, 0x9f, 0xf8, 0x9e];
    let (_, c, r, _) = run(&code, &[], |_, _| {});
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((c.r[EAX] >> 8) & 0xff, 0x03);
    assert!(c.cf, "sahf put back the carry lahf saved");
}

/// `cpuid` names the vendor and offers the FPU, MMX, `fxsave`, SSE and SSE2;
/// `rdtsc` counts up.
#[test]
fn cpuid_and_rdtsc() {
    let code = [0x31, 0xc0, 0x0f, 0xa2]; // xor eax, eax ; cpuid
    let (_, c, r, _) = run(&code, &[], |_, _| {});
    assert!(r.is_ok(), "{r:?}");
    let mut vendor = Vec::new();
    for n in [EBX, EDX, ECX] {
        vendor.extend_from_slice(&c.r[n].to_le_bytes());
    }
    assert_eq!(vendor, b"GenuineIntel");
    assert_eq!(c.r[EAX], 1);
    let code = [0xb8, 1, 0, 0, 0, 0x0f, 0xa2]; // mov eax, 1 ; cpuid
    let (_, c, r, _) = run(&code, &[], |_, _| {});
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.r[EDX], ext::CPUID_FEATURES);
    assert_eq!(c.r[EDX] & 1, 1, "the FPU");
    for bit in [23, 24, 25, 26] {
        assert_ne!(c.r[EDX] & (1 << bit), 0, "feature bit {bit}");
    }
    assert_eq!(c.r[ECX], ext::CPUID_FEATURES_ECX, "SSE3 only");
    let code = [0x0f, 0x31, 0x89, 0xc1, 0x0f, 0x31]; // rdtsc ; mov ecx, eax ; rdtsc
    let (_, c, r, _) = run(&code, &[], |_, _| {});
    assert!(r.is_ok(), "{r:?}");
    assert!(c.r[EAX] > c.r[ECX]);
}

/// `mov r/m, Sreg` (`8C`, #1335): the static C runtime's `66 8c 95 disp32` stores `ss` to its
/// frame. Memory takes 16 bits with or without `66`; a register takes the selector
/// zero-extended (32-bit operand size) or its low word (`66`); reg 6 is not a segment register.
#[test]
fn segment_registers_are_stored_as_windows_selectors() {
    // mov [esi], ss ; 66 mov [esi+2], cs ; mov eax, fs ; 66 mov cx, gs ; mov [esi+4], ds ; mov [esi+6], es
    let code = [
        0x8c, 0x16, 0x66, 0x8c, 0x4e, 0x02, 0x8c, 0xe0, 0x66, 0x8c, 0xe9, 0x8c, 0x5e, 0x04, 0x8c,
        0x46, 0x06,
    ];
    let (e, c, r, d) = run(&code, &[0xff; 8], |c, d| {
        c.r[ESI] = d;
        c.r[EAX] = 0xffff_ffff;
        c.r[ECX] = 0xffff_ffff;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(
        [
            e.mem.u16(d),
            e.mem.u16(d + 2),
            e.mem.u16(d + 4),
            e.mem.u16(d + 6)
        ],
        [0x23, 0x1b, 0x23, 0x23]
    );
    assert_eq!(c.r[EAX], 0x3b);
    assert_eq!(c.r[ECX], 0xffff_002b);
    let (_, _, r, _) = run(&[0x8c, 0xf0], &[], |_, _| {});
    assert!(r.is_err());
}
