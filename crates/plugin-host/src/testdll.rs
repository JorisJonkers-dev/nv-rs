// SPDX-License-Identifier: GPL-3.0-only
//! A made-up plugin DLL, assembled here from our own source for the tests: nothing of any real
//! plugin and no binary in the repository. It is a 32-bit PE with one section, one export table,
//! one import (`KERNEL32.dll!GetCurrentProcessId`) and a relocation table, and this source:
//!
//! ```c
//! static const char NAME[] = "TestPlugin";
//! static CommandInfo CMD = { "TestPluginAnswer", "", 0, "", 0, 0, 0, Execute, 0, 0, 0 };
//! static unsigned g_last_type, g_count, g_pid;
//! bool NVSEPlugin_Query(const NVSEInterface *nvse, PluginInfo *info) {
//!     info->infoVersion = 1; info->name = NAME; info->version = 7; return true;
//! }
//! bool NVSEPlugin_Load(const NVSEInterface *nvse) {
//!     nvse->SetOpcodeBase(0x4100);
//!     nvse->RegisterCommand(&CMD);
//!     PluginHandle h = nvse->GetPluginHandle();
//!     NVSEMessagingInterface *m = nvse->QueryInterface(kInterface_Messaging);
//!     m->RegisterListener(h, "NVSE", Listener);
//!     g_pid = GetCurrentProcessId();
//!     return true;
//! }
//! bool Execute(COMMAND_ARGS) { *result = 42.0; return true; }
//! void Listener(Message *msg) { g_last_type = msg->type; g_count++; }
//! ```
//!
//! [`build_ifaces`] adds, at the end of `Load`:
//!
//! ```c
//! for (id in 0, 1, 3, 4, 5, 6, 7, 8, 9) g_iface[id] = nvse->QueryInterface(id);
//! g_found = ((NVSECommandTableInterface *)g_iface[3])->GetByName("TestPluginAnswer");
//! ```
//!
//! [`build_mutex`] adds, at the end of `Load`, the shape of ShowOffNVSE.dll's own (a static
//! `std::mutex` taken and given back four times, eight calls into `msvcp140.dll`):
//!
//! ```c++
//! static std::mutex g_mtx;   // static data: type word 2, owner -1, count 0 (48 bytes)
//! int ok = 1;
//! for (int i = 4; i; --i) { if (_Mtx_lock(&g_mtx)) { ok = 0; break; } _Mtx_unlock(&g_mtx); }
//! g_extra = ok;
//! ```

pub const IMAGE_BASE: u32 = 0x1000_0000;
const SECTION_RVA: u32 = 0x1000;

// Offsets in the section.
pub const NAME: u32 = 0x00;
const CMD_NAME: u32 = 0x10;
const EMPTY: u32 = 0x30;
const SENDER: u32 = 0x34;
pub const G_LAST: u32 = 0x40;
pub const G_COUNT: u32 = 0x44;
pub const G_PID: u32 = 0x48;
pub const G_EXTRA: u32 = 0x4c;
/// `g_iface[10]` and `g_found` of [`build_ifaces`].
pub const G_IFACE: u32 = 0x700;
pub const G_FOUND: u32 = 0x728;
const CMD: u32 = 0x50;
const EXPORTS: u32 = 0x80;
const IMPORTS: u32 = 0x100;
const ILT: u32 = 0x130;
const IAT: u32 = 0x140;
const ILT2: u32 = 0x138;
const IAT2: u32 = 0x148;
const HINT: u32 = 0x150;
const DLL_NAME: u32 = 0x1c0;
const DLL_NAME2: u32 = 0x1e0;
/// [`build_mutex`]'s second import table, its function and its mutex object.
const MTX_ILT: u32 = 0x740;
const MTX_IAT: u32 = 0x750;
const MTX_HINT: u32 = 0x760;
const MTX_CODE: u32 = 0x780;
pub const G_MTX: u32 = 0x7c0;
const RELOCS: u32 = 0x200;
const CODE: u32 = 0x300;

pub const OPCODE_BASE: u32 = 0x4100;

fn put32(v: &mut [u8], at: u32, x: u32) {
    v[at as usize..at as usize + 4].copy_from_slice(&x.to_le_bytes());
}

fn put16(v: &mut [u8], at: u32, x: u16) {
    v[at as usize..at as usize + 2].copy_from_slice(&x.to_le_bytes());
}

fn put_str(v: &mut [u8], at: u32, s: &str) {
    v[at as usize..at as usize + s.len()].copy_from_slice(s.as_bytes());
}

fn abs(off: u32) -> u32 {
    IMAGE_BASE + SECTION_RVA + off
}

/// Assembles the DLL. `extra_import` adds a second import the host does not provide (to test the
/// report); `query_ok` false makes the query answer no; `spin` makes the command loop forever.
pub fn build(extra_import: Option<&str>, spin: bool) -> Vec<u8> {
    build_from(extra_import.map(|n| ("KERNEL32.dll", n)), spin)
}

/// [`build`] with the second import from a DLL of its own; its answer is stored in `G_EXTRA`.
pub fn build_from(extra_import: Option<(&str, &str)>, spin: bool) -> Vec<u8> {
    assemble(extra_import, spin, false, false, false)
}

/// [`build`] whose `Load` also takes and gives back a static `std::mutex` four times through
/// `MSVCP140.dll!_Mtx_lock` and `_Mtx_unlock`; `G_EXTRA` is 1 when every lock answered 0.
pub fn build_mutex() -> Vec<u8> {
    assemble(None, false, false, false, true)
}

/// [`build`] whose `Load` also asks for every interface and looks its own command up by name.
pub fn build_ifaces() -> Vec<u8> {
    assemble(None, false, false, true, false)
}

/// [`build`] whose `Load` also writes `0xCAFEBABE` to the game's address `0x00500123` and keeps
/// the word it reads from `0x00500200` in `G_EXTRA`.
pub fn build_patching() -> Vec<u8> {
    assemble(None, false, true, false, false)
}

/// [`build`] with the base-relocation data directory cleared: the declared image has no
/// relocations, so it can only work if it is mapped at its declared base.
pub fn build_no_relocs() -> Vec<u8> {
    let mut f = build(None, false);
    // Data directory 5 (base relocations) lives at opt + 96 + 8 * 5, and opt starts at 0x58.
    let dd = 0x58 + 96 + 8 * 5;
    f[dd..dd + 8].fill(0);
    f
}

/// Where [`build_with_entry`] puts its entry point's code in the section.
pub const ENTRY: u32 = 0x740;

/// [`build`] with an entry point (`DllMain(hinst, reason, reserved)`, stdcall) of `code`, which
/// reaches the section through `hinst` (the image base): no relocation of its own.
pub fn build_with_entry(code: &[u8]) -> Vec<u8> {
    assert!(ENTRY as usize + code.len() <= 0x800);
    let mut f = build(None, false);
    let at = 0x200 + ENTRY as usize;
    f[at..at + code.len()].copy_from_slice(code);
    put32(&mut f, 0x58 + 16, SECTION_RVA + ENTRY);
    f
}

fn assemble(
    extra_import: Option<(&str, &str)>,
    spin: bool,
    patch: bool,
    ifaces: bool,
    mutex: bool,
) -> Vec<u8> {
    assert!(!(mutex && extra_import.is_some()));
    let mut s = vec![0u8; 0x800];
    let mut relocs: Vec<u32> = Vec::new();
    put_str(&mut s, NAME, "TestPlugin");
    put_str(&mut s, CMD_NAME, "TestPluginAnswer");
    put_str(&mut s, SENDER, "NVSE");

    // CommandInfo: longName, shortName, opcode, help, needsParent+numParams, params, execute,
    // parse, eval, flags.
    let execute_at = CODE + 0xc0;
    put32(&mut s, CMD, abs(CMD_NAME));
    relocs.push(CMD);
    put32(&mut s, CMD + 4, abs(EMPTY));
    relocs.push(CMD + 4);
    put32(&mut s, CMD + 0x0c, abs(EMPTY));
    relocs.push(CMD + 0x0c);
    put32(&mut s, CMD + 0x18, abs(execute_at));
    relocs.push(CMD + 0x18);

    // Code.
    let mut c: Vec<u8> = Vec::new();
    let query_at = CODE;
    // Query(nvse, info)
    c.extend([0x8b, 0x44, 0x24, 0x08]); // mov eax,[esp+8]
    c.extend([0xc7, 0x00, 1, 0, 0, 0]); // mov dword [eax],1
    c.extend([0xc7, 0x40, 0x04]); // mov dword [eax+4], NAME
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(NAME).to_le_bytes());
    c.extend([0xc7, 0x40, 0x08, 7, 0, 0, 0]); // mov dword [eax+8],7
    c.extend([0xb8, 1, 0, 0, 0, 0xc3]); // mov eax,1; ret
                                        // Load(nvse)
    while c.len() < 0x40 {
        c.push(0xcc);
    }
    let load_at = CODE + c.len() as u32;
    c.extend([0x53, 0x56, 0x57]); // push ebx; push esi; push edi
    c.extend([0x8b, 0x5c, 0x24, 0x10]); // mov ebx,[esp+16]
    c.extend([0x68]);
    c.extend(OPCODE_BASE.to_le_bytes()); // push base
    c.extend([0xff, 0x53, 0x14, 0x83, 0xc4, 0x04]); // call [ebx+0x14]; add esp,4
    c.push(0x68);
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(CMD).to_le_bytes()); // push &CMD
    c.extend([0xff, 0x53, 0x10, 0x83, 0xc4, 0x04]); // call [ebx+0x10]; add esp,4
    c.extend([0xff, 0x53, 0x1c, 0x89, 0xc7]); // call [ebx+0x1c]; mov edi,eax
    c.extend([0x6a, 0x02, 0xff, 0x53, 0x18, 0x83, 0xc4, 0x04, 0x89, 0xc6]); // QueryInterface(2) -> esi
    c.push(0x68);
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(CODE + 0x100).to_le_bytes()); // push Listener
    c.push(0x68);
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(SENDER).to_le_bytes()); // push "NVSE"
    c.extend([0x57, 0xff, 0x56, 0x04, 0x83, 0xc4, 0x0c]); // push edi; call [esi+4]; add esp,12
    c.extend([0xff, 0x15]); // call [IAT]
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(IAT).to_le_bytes());
    c.push(0xa3); // mov [G_PID],eax
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(G_PID).to_le_bytes());
    if extra_import.is_some() {
        c.extend([0xff, 0x15]); // call [IAT2]: the import the host does not provide
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(IAT2).to_le_bytes());
        c.push(0xa3); // mov [G_EXTRA],eax
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(G_EXTRA).to_le_bytes());
    }
    if patch {
        c.extend([0xc7, 0x05]); // mov dword [0x00500123],0xCAFEBABE
        c.extend(0x0050_0123u32.to_le_bytes());
        c.extend(0xCAFE_BABEu32.to_le_bytes());
        c.push(0xa1); // mov eax,[0x00500200]
        c.extend(0x0050_0200u32.to_le_bytes());
        c.push(0xa3); // mov [G_EXTRA],eax
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(G_EXTRA).to_le_bytes());
    }
    // The interface walk, a function of its own at CODE + 0x180 (ebx still holds nvse).
    let walk_at = CODE + 0x180;
    if ifaces {
        let next = CODE + c.len() as u32 + 5;
        c.push(0xe8); // call walk
        c.extend((walk_at.wrapping_sub(next)).to_le_bytes());
    }
    if mutex {
        let next = CODE + c.len() as u32 + 5;
        c.push(0xe8); // call the mutex loop
        c.extend((MTX_CODE.wrapping_sub(next)).to_le_bytes());
        c.push(0xa3); // mov [G_EXTRA],eax
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(G_EXTRA).to_le_bytes());
    }
    c.extend([0xb8, 1, 0, 0, 0, 0x5f, 0x5e, 0x5b, 0xc3]); // mov eax,1; pop edi; pop esi; pop ebx; ret
    assert!(CODE + (c.len() as u32) <= execute_at);
    while (CODE + c.len() as u32) < execute_at {
        c.push(0xcc);
    }
    // Execute(..., result, ...) : *result = 42.0
    if spin {
        c.extend([0xeb, 0xfe]); // jmp $
    } else {
        c.extend([0x8b, 0x44, 0x24, 0x1c]); // mov eax,[esp+28]
        c.extend([0xc7, 0x00, 0, 0, 0, 0]); // mov dword [eax],0
        c.extend([0xc7, 0x40, 0x04, 0, 0, 0x45, 0x40]); // mov dword [eax+4],0x40450000
        c.extend([0xb8, 1, 0, 0, 0, 0xc3]);
    }
    while (CODE + c.len() as u32) < CODE + 0x100 {
        c.push(0xcc);
    }
    // Listener(msg): g_last = msg->type; g_count++
    c.extend([0x8b, 0x44, 0x24, 0x04, 0x8b, 0x40, 0x04]); // mov eax,[esp+4]; mov eax,[eax+4]
    c.push(0xa3);
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(G_LAST).to_le_bytes());
    c.extend([0xff, 0x05]); // inc dword [G_COUNT]
    relocs.push(CODE + c.len() as u32);
    c.extend(abs(G_COUNT).to_le_bytes());
    c.push(0xc3);
    if ifaces {
        while (CODE + c.len() as u32) < walk_at {
            c.push(0xcc);
        }
        for id in [0u8, 1, 3, 4, 5, 6, 7, 8, 9] {
            c.extend([0x6a, id, 0xff, 0x53, 0x18, 0x83, 0xc4, 0x04]); // push id; call [ebx+0x18]; add esp,4
            c.push(0xa3); // mov [g_iface + 4 * id],eax
            relocs.push(CODE + c.len() as u32);
            c.extend(abs(G_IFACE + 4 * u32::from(id)).to_le_bytes());
        }
        c.push(0xa1); // mov eax,[g_iface + 12]
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(G_IFACE + 12).to_le_bytes());
        c.push(0x68); // push "TestPluginAnswer"
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(CMD_NAME).to_le_bytes());
        c.extend([0xff, 0x50, 0x10, 0x83, 0xc4, 0x04]); // call [eax+0x10] (GetByName); add esp,4
        c.push(0xa3); // mov [g_found],eax
        relocs.push(CODE + c.len() as u32);
        c.extend(abs(G_FOUND).to_le_bytes());
        c.push(0xc3);
    }
    assert!(CODE + (c.len() as u32) <= G_IFACE);
    assert!(RELOCS + 8 + 2 * relocs.len() as u32 <= CODE);
    s[CODE as usize..CODE as usize + c.len()].copy_from_slice(&c);

    // Exports.
    let names = EXPORTS + 0x30;
    let n_load = names + 0x20;
    let n_query = n_load + 0x10;
    let dll = n_query + 0x14;
    put32(&mut s, EXPORTS + 12, SECTION_RVA + dll);
    put_str(&mut s, dll, "test.dll");
    put32(&mut s, EXPORTS + 16, 1);
    put32(&mut s, EXPORTS + 20, 2);
    put32(&mut s, EXPORTS + 24, 2);
    put32(&mut s, EXPORTS + 28, SECTION_RVA + EXPORTS + 0x28);
    put32(&mut s, EXPORTS + 32, SECTION_RVA + EXPORTS + 0x30);
    put32(&mut s, EXPORTS + 36, SECTION_RVA + EXPORTS + 0x38);
    put32(&mut s, EXPORTS + 0x28, SECTION_RVA + load_at);
    put32(&mut s, EXPORTS + 0x2c, SECTION_RVA + query_at);
    put32(&mut s, EXPORTS + 0x30, SECTION_RVA + n_load);
    put32(&mut s, EXPORTS + 0x34, SECTION_RVA + n_query);
    put16(&mut s, EXPORTS + 0x38, 0);
    put16(&mut s, EXPORTS + 0x3a, 1);
    put_str(&mut s, n_load, "NVSEPlugin_Load");
    put_str(&mut s, n_query, "NVSEPlugin_Query");

    // Imports: one descriptor, one or two functions.
    put32(&mut s, IMPORTS, SECTION_RVA + ILT);
    put32(&mut s, IMPORTS + 12, SECTION_RVA + DLL_NAME);
    put32(&mut s, IMPORTS + 16, SECTION_RVA + IAT);
    put_str(&mut s, DLL_NAME, "KERNEL32.dll");
    put_str(&mut s, HINT + 2, "GetCurrentProcessId");
    put32(&mut s, ILT, SECTION_RVA + HINT);
    put32(&mut s, IAT, SECTION_RVA + HINT);
    if let Some((dll, name)) = extra_import {
        put_str(&mut s, DLL_NAME2, dll);
        put_str(&mut s, HINT + 0x1a + 2, name);
        put32(&mut s, ILT2, SECTION_RVA + HINT + 0x1a);
        put32(&mut s, IAT2, SECTION_RVA + HINT + 0x1a);
        put32(&mut s, IMPORTS + 20, SECTION_RVA + ILT2);
        put32(&mut s, IMPORTS + 20 + 12, SECTION_RVA + DLL_NAME2);
        put32(&mut s, IMPORTS + 20 + 16, SECTION_RVA + IAT2);
    }

    if mutex {
        // The static mutex as the plugins' own data has it: type 2, owner -1, count 0.
        put32(&mut s, G_MTX, 2);
        put32(&mut s, G_MTX + 40, u32::MAX);
        // The second descriptor: MSVCP140.dll with two functions.
        put_str(&mut s, DLL_NAME2, "MSVCP140.dll");
        put_str(&mut s, MTX_HINT + 2, "_Mtx_lock");
        put_str(&mut s, MTX_HINT + 0x0c + 2, "_Mtx_unlock");
        for (i, hint) in [MTX_HINT, MTX_HINT + 0x0c].into_iter().enumerate() {
            put32(&mut s, MTX_ILT + 4 * i as u32, SECTION_RVA + hint);
            put32(&mut s, MTX_IAT + 4 * i as u32, SECTION_RVA + hint);
        }
        put32(&mut s, IMPORTS + 20, SECTION_RVA + MTX_ILT);
        put32(&mut s, IMPORTS + 20 + 12, SECTION_RVA + DLL_NAME2);
        put32(&mut s, IMPORTS + 20 + 16, SECTION_RVA + MTX_IAT);
        // The loop.
        let mut m: Vec<u8> = Vec::new();
        let mut call = |m: &mut Vec<u8>, slot: u32| {
            m.push(0x68); // push &g_mtx
            relocs.push(MTX_CODE + m.len() as u32);
            m.extend(abs(G_MTX).to_le_bytes());
            m.extend([0xff, 0x15]); // call [slot]
            relocs.push(MTX_CODE + m.len() as u32);
            m.extend(abs(slot).to_le_bytes());
            m.extend([0x83, 0xc4, 0x04]); // add esp,4
        };
        m.extend([0x56, 0xbe, 4, 0, 0, 0]); // push esi; mov esi,4
        let top = m.len();
        call(&mut m, MTX_IAT);
        m.extend([0x85, 0xc0, 0x75, 0]); // test eax,eax; jnz bad
        let jnz = m.len();
        call(&mut m, MTX_IAT + 4);
        m.push(0x4e); // dec esi
        let back = top as i32 - (m.len() as i32 + 2);
        m.extend([0x75, back as i8 as u8]); // jnz top
        m.extend([0xb8, 1, 0, 0, 0, 0x5e, 0xc3]); // mov eax,1; pop esi; ret
        m[jnz - 1] = (m.len() - jnz) as u8;
        m.extend([0x31, 0xc0, 0x5e, 0xc3]); // bad: xor eax,eax; pop esi; ret
        assert!(MTX_CODE + m.len() as u32 <= G_MTX);
        s[MTX_CODE as usize..MTX_CODE as usize + m.len()].copy_from_slice(&m);
    }

    // Relocations: one block for the page.
    let size = 8 + 2 * relocs.len() as u32;
    let size = (size + 3) & !3;
    put32(&mut s, RELOCS, SECTION_RVA);
    put32(&mut s, RELOCS + 4, size);
    for (i, r) in relocs.iter().enumerate() {
        put16(
            &mut s,
            RELOCS + 8 + 2 * i as u32,
            0x3000 | ((*r as u16 + SECTION_RVA as u16) & 0xfff),
        );
    }
    let reloc_size = size;

    // The file: DOS header, PE header, optional header, one section.
    let raw_size = (s.len() as u32 + 0x1ff) & !0x1ff;
    let mut f = vec![0u8; 0x200 + raw_size as usize];
    f[0] = b'M';
    f[1] = b'Z';
    put32(&mut f, 0x3c, 0x40);
    f[0x40..0x44].copy_from_slice(b"PE\0\0");
    put16(&mut f, 0x44, 0x14c);
    put16(&mut f, 0x46, 1);
    put16(&mut f, 0x54, 0xe0);
    put16(&mut f, 0x56, 0x2102);
    let o = 0x58;
    put16(&mut f, o, 0x10b);
    put32(&mut f, o + 16, 0);
    put32(&mut f, o + 28, IMAGE_BASE);
    put32(&mut f, o + 32, 0x1000);
    put32(&mut f, o + 36, 0x200);
    put32(
        &mut f,
        o + 56,
        SECTION_RVA + ((s.len() as u32 + 0xfff) & !0xfff),
    );
    put32(&mut f, o + 60, 0x200);
    put32(&mut f, o + 92, 16);
    let dd = o + 96;
    put32(&mut f, dd, SECTION_RVA + EXPORTS);
    put32(&mut f, dd + 4, 0x60);
    put32(&mut f, dd + 8, SECTION_RVA + IMPORTS);
    put32(&mut f, dd + 12, 60);
    put32(&mut f, dd + 40, SECTION_RVA + RELOCS);
    put32(&mut f, dd + 44, reloc_size);
    let sh = o + 0xe0;
    put_str(&mut f, sh, ".text");
    put32(&mut f, sh + 8, s.len() as u32);
    put32(&mut f, sh + 12, SECTION_RVA);
    put32(&mut f, sh + 16, raw_size);
    put32(&mut f, sh + 20, 0x200);
    put32(&mut f, sh + 36, 0xe000_0060);
    f[0x200..0x200 + s.len()].copy_from_slice(&s);
    f
}

/// A made-up runtime DLL (what a test supplies for `msvcp140.dll`): one section, exports that are
/// each a few bytes of code, a dummy relocation, and an entry point that counts its calls in the
/// word at the section's offset 0x10 (`DllMain` answers true).
pub fn build_runtime(exports: &[(&str, &[u8])]) -> Vec<u8> {
    let base = 0x2000_0000u32;
    let mut s = vec![0u8; 0x600];
    let code0 = 0x300u32;
    let mut at = code0;
    let mut addr = Vec::new();
    // entry: inc dword [base+rva+0x10]; mov eax,1; ret 12
    let entry = at;
    s[at as usize..at as usize + 6].copy_from_slice(&[0xff, 0x05, 0, 0, 0, 0]);
    put32(&mut s, at + 2, base + SECTION_RVA + 0x10);
    s[at as usize + 6..at as usize + 14].copy_from_slice(&[0xb8, 1, 0, 0, 0, 0xc2, 12, 0]);
    at += 16;
    for (_, code) in exports {
        s[at as usize..at as usize + code.len()].copy_from_slice(code);
        addr.push(at);
        at += (code.len() as u32 + 15) & !15;
    }
    // Export table: names sorted, in the order given (the caller sorts).
    let ex = 0x40u32;
    let n = exports.len() as u32;
    let funcs = ex + 0x28;
    let names = funcs + 4 * n;
    let ords = names + 4 * n;
    let strs = ords + 2 * n;
    put32(&mut s, ex + 16, 1);
    put32(&mut s, ex + 20, n);
    put32(&mut s, ex + 24, n);
    put32(&mut s, ex + 28, SECTION_RVA + funcs);
    put32(&mut s, ex + 32, SECTION_RVA + names);
    put32(&mut s, ex + 36, SECTION_RVA + ords);
    let mut sp = strs;
    for (i, (name, _)) in exports.iter().enumerate() {
        put32(&mut s, funcs + 4 * i as u32, SECTION_RVA + addr[i]);
        put32(&mut s, names + 4 * i as u32, SECTION_RVA + sp);
        put16(&mut s, ords + 2 * i as u32, i as u16);
        put_str(&mut s, sp, name);
        sp += name.len() as u32 + 1;
    }
    assert!(sp < 0x200);
    // Relocations: the entry's own absolute address, and one for the page.
    let relocs = 0x220u32;
    put32(&mut s, relocs, SECTION_RVA);
    put32(&mut s, relocs + 4, 12);
    put16(
        &mut s,
        relocs + 8,
        0x3000 | ((entry + 2 + SECTION_RVA) & 0xfff) as u16,
    );
    put16(&mut s, relocs + 10, 0);
    let raw_size = 0x600u32;
    let mut f = vec![0u8; 0x200 + raw_size as usize];
    f[0] = b'M';
    f[1] = b'Z';
    put32(&mut f, 0x3c, 0x40);
    f[0x40..0x44].copy_from_slice(b"PE\0\0");
    put16(&mut f, 0x44, 0x14c);
    put16(&mut f, 0x46, 1);
    put16(&mut f, 0x54, 0xe0);
    put16(&mut f, 0x56, 0x2102);
    let o = 0x58;
    put16(&mut f, o, 0x10b);
    put32(&mut f, o + 16, SECTION_RVA + entry);
    put32(&mut f, o + 28, base);
    put32(&mut f, o + 32, 0x1000);
    put32(&mut f, o + 36, 0x200);
    put32(&mut f, o + 56, SECTION_RVA + 0x1000);
    put32(&mut f, o + 60, 0x200);
    put32(&mut f, o + 92, 16);
    let dd = o + 96;
    put32(&mut f, dd, SECTION_RVA + ex);
    put32(&mut f, dd + 4, 0x100);
    put32(&mut f, dd + 40, SECTION_RVA + relocs);
    put32(&mut f, dd + 44, 12);
    let sh = o + 0xe0;
    put_str(&mut f, sh, ".text");
    put32(&mut f, sh + 8, s.len() as u32);
    put32(&mut f, sh + 12, SECTION_RVA);
    put32(&mut f, sh + 16, raw_size);
    put32(&mut f, sh + 20, 0x200);
    put32(&mut f, sh + 36, 0xe000_0060);
    f[0x200..0x200 + s.len()].copy_from_slice(&s);
    f
}

/// A made-up executable for the code-image tests: image base 0x400000, a `.text` of `text`
/// at 0x401000 (and a `.bind` section when `packed`), nothing else.
pub fn build_exe(text: &[u8], packed: bool) -> Vec<u8> {
    let base = 0x0040_0000u32;
    let nsec = if packed { 2 } else { 1 };
    let raw = (text.len() as u32 + 0x1ff) & !0x1ff;
    let mut f = vec![0u8; 0x200 + (raw as usize) * nsec];
    f[0] = b'M';
    f[1] = b'Z';
    put32(&mut f, 0x3c, 0x40);
    f[0x40..0x44].copy_from_slice(b"PE\0\0");
    put16(&mut f, 0x44, 0x14c);
    put16(&mut f, 0x46, nsec as u16);
    put16(&mut f, 0x54, 0xe0);
    put16(&mut f, 0x56, 0x0102);
    let o = 0x58;
    put16(&mut f, o, 0x10b);
    put32(&mut f, o + 16, 0x1000);
    put32(&mut f, o + 28, base);
    put32(&mut f, o + 32, 0x1000);
    put32(&mut f, o + 36, 0x200);
    put32(&mut f, o + 56, 0x1000 + 0x1000 * nsec as u32);
    put32(&mut f, o + 60, 0x200);
    put32(&mut f, o + 92, 16);
    for (i, name) in [".text", ".bind"].iter().take(nsec).enumerate() {
        let sh = o + 0xe0 + 40 * i as u32;
        put_str(&mut f, sh, name);
        put32(&mut f, sh + 8, text.len() as u32);
        put32(&mut f, sh + 12, 0x1000 + 0x1000 * i as u32);
        put32(&mut f, sh + 16, raw);
        put32(&mut f, sh + 20, 0x200 + raw * i as u32);
        let at = 0x200 + (raw as usize) * i;
        f[at..at + text.len()].copy_from_slice(text);
    }
    f
}
