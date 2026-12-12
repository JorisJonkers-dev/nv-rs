// SPDX-License-Identifier: GPL-3.0-only
//! The AI task manager's queues and threads from the Xbox PDB source unit `aitaskmanager`: one
//! tasklet's message loop (`Process`, `RunToCompletion` and the dispatch of one message), the
//! ten-entry task ring, the worker threads' constructor, destructor, start-up, shut-down and
//! semaphores, the `MobileObjectMessage` queue with its free-list pool of 0x1000 nodes, and
//! `AITaskManager` itself: its constructor, destructor and the two scheduling passes.

use super::ai_task_manager::{self, delete_if, end_message, enter, leave};
use super::high_process;
use super::FAMILY;
use crate::{crt, dispatch, facegen, game_update, interface, multibound, pathing, process};
use engine_core::ptr::Ptr;
use engine_core::typed::leaf;
use engine_core::{typed_call, Engine};

/// The word at `this + offset`.
#[inline]
fn word(e: &Engine, this: Ptr, offset: u32) -> u32 {
    e.mem.u32(this.addr().wrapping_add(offset))
}

/// `value` stored as the word at `this + offset`.
#[inline]
fn set_word(e: &mut Engine, this: Ptr, offset: u32, value: u32) {
    e.mem.set_u32(this.addr().wrapping_add(offset), value);
}

/// `this + offset`.
#[inline]
fn at(this: Ptr, offset: u32) -> Ptr {
    Ptr::new(this.addr().wrapping_add(offset))
}

/// A tasklet's message queue (+0x1c), its high actor count (+0x30) and its end type (+0x34).
const QUEUE: u32 = 0x1c;
const HIGH_ACTOR_COUNT: u32 = 0x30;
const END_TYPE: u32 = 0x34;

// Typed from 008c81c0
/// One `MobileObjectMessage` handed to its tasklet (unnamed in the engine map): a count message
/// (type 0) stores its count as the high actor count and goes to `HandleCountMessage` (vtable
/// +0x10), a mob message (type 1) hands its mob to `HandleMobMessage` (+0x14), an end message
/// (type 2) hands `end_type` to `HandleEndMessage` (+0x18) and answers false. Any other type does
/// nothing. True: keep draining.
pub fn dispatch_message(e: &mut Engine, this: Ptr, message: Ptr, end_type: u32) -> bool {
    match word(e, message, 0) {
        0 => {
            let count = word(e, message, 4);
            set_word(e, this, HIGH_ACTOR_COUNT, count);
            e.vcall(this.addr(), 0x10, &[count]);
            true
        }
        1 => {
            let mob = word(e, message, 8);
            e.vcall(this.addr(), 0x14, &[mob]);
            true
        }
        2 => {
            e.vcall(this.addr(), 0x18, &[end_type]);
            false
        }
        _ => true,
    }
}

// Typed from 008c8130
/// `MobileObjectTaskletData::Process`: a message on the stack set to an end message, then the
/// queue's messages (its vtable +0x10) dispatched with the end type until one ends the run. A
/// queue that runs dry marks the tasklet's yield byte (`006ea330`) first.
pub fn process(e: &mut Engine, this: Ptr) {
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_8190, end_message(e, message));
        loop {
            if !e
                .vcall(word_addr(this, QUEUE), 0x10, &[message.addr()])
                .bool()
            {
                typed_call!(
                    pathing::FAMILY,
                    0x006e_a330,
                    pathing::task_messages::task_data_set_cancelled(e, this)
                );
                return;
            }
            let end_type = word(e, this, END_TYPE);
            if !typed_call!(
                FAMILY,
                0x008c_81c0,
                dispatch_message(e, this, message, end_type)
            ) {
                return;
            }
        }
    });
}

/// The address `this + offset` (an embedded object a virtual call goes to).
#[inline]
fn word_addr(this: Ptr, offset: u32) -> u32 {
    this.addr().wrapping_add(offset)
}

// Typed from 008c8240
/// `MobileObjectTaskletData::RunToCompletion`: `end_type` stored as the end type, then the queue's
/// messages (its vtable +0xc) dispatched with it until the queue runs dry or one ends the run.
pub fn run_to_completion(e: &mut Engine, this: Ptr, end_type: u32) {
    set_word(e, this, END_TYPE, end_type);
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_8190, end_message(e, message));
        loop {
            if !e
                .vcall(word_addr(this, QUEUE), 0xc, &[message.addr()])
                .bool()
            {
                return;
            }
            if !typed_call!(
                FAMILY,
                0x008c_81c0,
                dispatch_message(e, this, message, end_type)
            ) {
                return;
            }
        }
    });
}

// Typed from 008c9a20
/// A `MobileObjectMessage` set to a count message (unnamed in the engine map): type 0, `count`, no
/// mob. Returns `this`.
pub fn count_message(e: &mut Engine, this: Ptr, count: u32) -> Ptr {
    set_word(e, this, 0, 0);
    set_word(e, this, 4, count);
    set_word(e, this, 8, 0);
    this
}

// Typed from 008c9a50
/// A `MobileObjectMessage` set to a mob message (unnamed in the engine map): type 1 and `mob`; the
/// count is left as it was. Returns `this`.
pub fn mob_message(e: &mut Engine, this: Ptr, mob: u32) -> Ptr {
    set_word(e, this, 0, 1);
    set_word(e, this, 8, mob);
    this
}

/// The task ring's ten entries (+0x18), its count (+0x40) and its head (+0x44).
const RING: u32 = 0x18;
const RING_COUNT: u32 = 0x40;
const RING_HEAD: u32 = 0x44;
const RING_SIZE: i32 = 10;

// Typed from 008c9a80
/// `AITaskQueue::Enqueue`: `value` put at the ring's tail while fewer than ten are queued (the
/// count and head are signed words), and counted.
pub fn enqueue(e: &mut Engine, this: Ptr, value: u32) {
    let count = word(e, this, RING_COUNT).cast_signed();
    if count < RING_SIZE {
        let mut index = word(e, this, RING_HEAD).cast_signed().wrapping_add(count);
        if index >= RING_SIZE {
            index = index.wrapping_sub(RING_SIZE);
        }
        set_word(
            e,
            this,
            RING.wrapping_add(index.cast_unsigned().wrapping_mul(4)),
            value,
        );
        set_word(e, this, RING_COUNT, count.wrapping_add(1).cast_unsigned());
    }
}

// Typed from 008c9cf0
/// `AITaskQueue::Dequeue`: under the ring's critical section (its first word), the entry at the
/// head taken, the count lowered and the head advanced (wrapping at ten); 0 for an empty ring.
pub fn dequeue(e: &mut Engine, this: Ptr) -> u32 {
    enter(e, this.addr());
    let mut value = 0;
    let count = word(e, this, RING_COUNT).cast_signed();
    if count > 0 {
        let head = word(e, this, RING_HEAD).cast_signed();
        value = word(
            e,
            this,
            RING.wrapping_add(head.cast_unsigned().wrapping_mul(4)),
        );
        set_word(e, this, RING_COUNT, count.wrapping_sub(1).cast_unsigned());
        let mut next = head.wrapping_add(1);
        if next >= RING_SIZE {
            next = 0;
        }
        set_word(e, this, RING_HEAD, next.cast_unsigned());
    }
    leave(e, this.addr());
    value
}

/// The worker thread's semaphores (+0x30 start, +0x3c done), kill byte (+0x48), index (+0x4c),
/// Havok memory router (+0x50) and scratch block (+0x74, 0x16800 bytes).
const START: u32 = 0x30;
const DONE: u32 = 0x3c;
const KILL: u32 = 0x48;
const INDEX: u32 = 0x4c;
const ROUTER: u32 = 0x50;
const SCRATCH: u32 = 0x74;
const SCRATCH_SIZE: u32 = 0x16800;

/// `BSThread`'s constructor (`00aa6360`) and destructor (`00aa63c0`), the semaphore's constructor
/// (`0086c6a0`: initial 0, maximum 10), destructor (`0055a2d0`), wait (`004424e0`) and release
/// (`00442550`), the router's constructor (`00c85770`) and destructor (`0052d240`), and the
/// secondary signal (`008c7490`).
const THREAD_NEW: u32 = 0x00aa_6360;
const THREAD_DROP: u32 = 0x00aa_63c0;
const SEMAPHORE_NEW: u32 = 0x0086_c6a0;
const SEMAPHORE_DROP: u32 = 0x0055_a2d0;
const SEMAPHORE_WAIT: u32 = 0x0044_24e0;
const SEMAPHORE_RELEASE: u32 = 0x0044_2550;
const ROUTER_NEW: u32 = 0x00c8_5770;
const ROUTER_DROP: u32 = 0x0052_d240;
const SIGNAL: u32 = 0x008c_7490;
/// `AITaskThread`'s vtable.
const VTABLE_THREAD: u32 = 0x0108_5818;

// Typed from 008c9bd0
/// `AITaskThread::AITaskThread`: the `BSThread` base, the vtable, the two semaphores (0 of 10),
/// the memory router, the worker index and the kill byte cleared. Returns `this`.
pub fn thread_new(e: &mut Engine, this: Ptr, index: u32) -> Ptr {
    e.call(THREAD_NEW, &[this.addr()]);
    set_word(e, this, 0, VTABLE_THREAD);
    e.call(SEMAPHORE_NEW, &[word_addr(this, START), 0, 10]);
    e.call(SEMAPHORE_NEW, &[word_addr(this, DONE), 0, 10]);
    e.call(ROUTER_NEW, &[word_addr(this, ROUTER)]);
    set_word(e, this, INDEX, index);
    e.mem.set_u8(word_addr(this, KILL), 0);
    this
}

/// `BSThread`'s start (`00aa6430`: stack size, two zeros), its processor (`00aa6550`) and its name
/// (`00aa6540`, `01085804`).
const THREAD_CREATE: u32 = 0x00aa_6430;
const THREAD_SET_PROCESSOR: u32 = 0x00aa_6550;
const THREAD_SET_NAME: u32 = 0x00aa_6540;
const THREAD_NAME: u32 = 0x0108_5804;

// Typed from 008c9ae0
/// `AITaskThreadManager::AddThread`: while fewer than three (+0xc), a new `AITaskThread` (0x78
/// bytes; null when the allocation fails) stored in the next slot, started with a 64 KiB stack,
/// put on `processor` and named, and counted.
pub fn add_thread(e: &mut Engine, this: Ptr, processor: u32) {
    let count = word(e, this, 0xc).cast_signed();
    if count >= 3 {
        return;
    }
    let thread = typed_call!(crt::FAMILY, 0x0040_1000, crt::crt_a::operator_new(e, 0x78));
    let thread = if thread.is_null() {
        Ptr::NULL
    } else {
        typed_call!(FAMILY, 0x008c_9bd0, thread_new(e, thread, processor))
    };
    set_word(
        e,
        this,
        count.cast_unsigned().wrapping_mul(4),
        thread.addr(),
    );
    e.call(THREAD_CREATE, &[thread.addr(), 0x10000, 0, 0]);
    e.call(THREAD_SET_PROCESSOR, &[thread.addr(), processor]);
    e.call(THREAD_SET_NAME, &[thread.addr(), THREAD_NAME]);
    set_word(e, this, 0xc, count.wrapping_add(1).cast_unsigned());
}

/// The task ring the workers drain (`011dfb98`).
const TASK_RING: u32 = 0x011d_fb98;

// Typed from 008c9c70
/// `AITaskThread::ThreadProc`: start-up, then until the kill byte is set after a wait on the
/// start semaphore: every tasklet on the ring run to completion with the worker index, and the
/// done semaphore released. Shut-down, and 0.
pub fn thread_proc(e: &mut Engine, this: Ptr) -> u32 {
    typed_call!(FAMILY, 0x008c_9d70, on_startup(e, this));
    loop {
        e.call(SEMAPHORE_WAIT, &[word_addr(this, START)]);
        if e.mem.u8(word_addr(this, KILL)) != 0 {
            break;
        }
        loop {
            let tasklet = typed_call!(FAMILY, 0x008c_9cf0, dequeue(e, Ptr::new(TASK_RING)));
            if tasklet == 0 {
                break;
            }
            let index = word(e, this, INDEX);
            typed_call!(
                FAMILY,
                0x008c_8240,
                run_to_completion(e, Ptr::new(tasklet), index)
            );
        }
        e.call(SEMAPHORE_RELEASE, &[word_addr(this, DONE)]);
    }
    typed_call!(FAMILY, 0x008c_9e40, on_shutdown(e, this));
    0
}

/// `hkMemorySystem::getInstance` (`00cbbfc0`), `hkBaseSystem::initThread` (`00cbb930`) and
/// `quitThread` (`00cbb990`), the router's setters of +0xc (`0041fd00`) and +0x18 (`00984f60`),
/// its scratch block (`008c70c0`), `TESDataHandler::CreateThreadSafeFiles` (`00462ee0`) with its
/// owner (`011c3f2c`), and the router's name (`01085820`).
const MEMORY_SYSTEM: u32 = 0x00cb_bfc0;
const INIT_THREAD: u32 = 0x00cb_b930;
const QUIT_THREAD: u32 = 0x00cb_b990;
const ROUTER_SET_C: u32 = 0x0041_fd00;
const ROUTER_SET_18: u32 = 0x0098_4f60;
const ROUTER_SET_BLOCK: u32 = 0x008c_70c0;
const CREATE_THREAD_SAFE_FILES: u32 = 0x0046_2ee0;
const THREAD_SAFE_FILES_OWNER: u32 = 0x011c_3f2c;
const ROUTER_NAME: u32 = 0x0108_5820;

/// The router's word at +0x10 (`0044edb0`).
fn router_word(e: &mut Engine, router: u32) -> u32 {
    typed_call!(
        facegen::FAMILY,
        0x0044_edb0,
        facegen::keyframe::word_at_10(e, Ptr::new(router))
    )
}

// Typed from 008c9d70
/// `AITaskThread::OnStartup`: the memory system's `threadInit` (vtable +0xc: router, name, 1) and
/// `hkBaseSystem::initThread` on the router, the router's word +0x10 copied to its +0xc and
/// +0x18, the scratch block allocated from that allocator (vtable +4) into +0x74 and handed to the
/// router, and the data handler's thread-safe files created.
pub fn on_startup(e: &mut Engine, this: Ptr) {
    let router = word_addr(this, ROUTER);
    let memory = e.call(MEMORY_SYSTEM, &[]).u32();
    e.vcall(memory, 0x0c, &[router, ROUTER_NAME, 1]);
    e.call(INIT_THREAD, &[router]);
    let value = router_word(e, router);
    e.call(ROUTER_SET_C, &[router, value]);
    let value = router_word(e, router);
    e.call(ROUTER_SET_18, &[router, value]);
    let allocator = router_word(e, router);
    let block = e.vcall(allocator, 0x04, &[SCRATCH_SIZE]).u32();
    set_word(e, this, SCRATCH, block);
    let router = typed_call!(leaf::FAMILY, 0x0068_15c0, leaf::same_word(e, router));
    e.call(ROUTER_SET_BLOCK, &[router, block, SCRATCH_SIZE]);
    let owner = e.mem.u32(THREAD_SAFE_FILES_OWNER);
    e.call(CREATE_THREAD_SAFE_FILES, &[owner]);
}

// Typed from 008c9e40
/// `AITaskThread::OnShutdown`: the scratch block freed by the router's allocator (vtable +8: block,
/// size), `hkBaseSystem::quitThread`, the memory system's `threadQuit` (vtable +0x10: router, 1)
/// and the router's block cleared.
pub fn on_shutdown(e: &mut Engine, this: Ptr) {
    let router = word_addr(this, ROUTER);
    let allocator = router_word(e, router);
    let block = word(e, this, SCRATCH);
    e.vcall(allocator, 0x08, &[block, SCRATCH_SIZE]);
    e.call(QUIT_THREAD, &[]);
    let memory = e.call(MEMORY_SYSTEM, &[]).u32();
    e.vcall(memory, 0x10, &[router, 1]);
    let router = typed_call!(leaf::FAMILY, 0x0068_15c0, leaf::same_word(e, router));
    e.call(ROUTER_SET_BLOCK, &[router, 0, 0]);
}

// Typed from 008c9ec0
/// `AITaskThread`'s scalar deleting destructor: [`thread_drop`], then `operator delete` for bit 0
/// of `flags`. Returns `this`.
pub fn thread_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_9ef0, thread_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c9ef0
/// `AITaskThread`'s destructor: the router, the done and the start semaphore, then the `BSThread`
/// base.
pub fn thread_drop(e: &mut Engine, this: Ptr) {
    e.call(ROUTER_DROP, &[word_addr(this, ROUTER)]);
    e.call(SEMAPHORE_DROP, &[word_addr(this, DONE)]);
    e.call(SEMAPHORE_DROP, &[word_addr(this, START)]);
    e.call(THREAD_DROP, &[this.addr()]);
}

/// The thread manager's count of threads (+0xc after the three slots).
const THREAD_COUNT: u32 = 0xc;

// Typed from 008c9f70
/// `AITaskThreadManager`'s release of every thread's start semaphore (unnamed in the engine map).
pub fn release_all(e: &mut Engine, this: Ptr) {
    let count = word(e, this, THREAD_COUNT).cast_signed();
    for index in 0..count.max(0).cast_unsigned() {
        let thread = Ptr::new(word(e, this, index * 4));
        typed_call!(FAMILY, 0x008c_9fb0, release_start(e, thread));
    }
}

// Typed from 008c9fb0
/// A worker's start semaphore released (unnamed in the engine map).
pub fn release_start(e: &mut Engine, this: Ptr) {
    e.call(SEMAPHORE_RELEASE, &[word_addr(this, START)]);
}

// Typed from 008c9fd0
/// `AITaskThreadManager`'s secondary signal (`008c7490`) to every thread (unnamed in the engine
/// map).
pub fn signal_all(e: &mut Engine, this: Ptr) {
    let count = word(e, this, THREAD_COUNT).cast_signed();
    for index in 0..count.max(0).cast_unsigned() {
        let thread = word(e, this, index * 4);
        e.call(SIGNAL, &[thread]);
    }
}

// Typed from 008ca010
/// A message pushed on a tasklet's queue (its vtable +4) (unnamed in the engine map).
pub fn push_message(e: &mut Engine, this: Ptr, message: Ptr) {
    e.vcall(word_addr(this, QUEUE), 4, &[message.addr()]);
}

// Typed from 008ca040
/// An end message built on the stack and pushed on a tasklet's queue (unnamed in the engine map).
pub fn push_end_message(e: &mut Engine, this: Ptr) {
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_8190, end_message(e, message));
        e.vcall(word_addr(this, QUEUE), 4, &[message.addr()]);
    });
}

// Typed from 008ca2e0
/// The start semaphore of the thread in slot `index` released (unnamed in the engine map).
pub fn release_thread(e: &mut Engine, threads: Ptr, index: u32) {
    let thread = Ptr::new(word(e, threads, index.wrapping_mul(4)));
    typed_call!(FAMILY, 0x008c_9fb0, release_start(e, thread));
}

/// The thread manager (`011dfc24`) and the manager's parallel pass byte (+0x10180).
const THREAD_MANAGER: u32 = 0x011d_fc24;
const PARALLEL: u32 = 0x0001_0180;

// Typed from 008ca300
/// The end of a parallel pass (unnamed in the engine map): when the manager's byte at +0x10180 is
/// set, thread 2 signalled and the byte cleared.
pub fn finish_parallel(e: &mut Engine, this: Ptr) {
    if e.mem.u8(word_addr(this, PARALLEL)) != 0 {
        typed_call!(
            FAMILY,
            0x008c_a330,
            signal_thread(e, Ptr::new(THREAD_MANAGER), 2)
        );
        e.mem.set_u8(word_addr(this, PARALLEL), 0);
    }
}

// Typed from 008ca330
/// The secondary signal (`008c7490`) to the thread in slot `index` (unnamed in the engine map).
pub fn signal_thread(e: &mut Engine, threads: Ptr, index: u32) {
    let thread = word(e, threads, index.wrapping_mul(4));
    e.call(SIGNAL, &[thread]);
}

/// The pool's vtables (`01085834`, its base `0108583c`), the queue's (`01085844`, its bases
/// `01085864` and `01085884`).
const VTABLE_POOL: u32 = 0x0108_5834;
const VTABLE_POOL_BASE: u32 = 0x0108_583c;
const VTABLE_COMMON_QUEUE: u32 = 0x0108_5844;
const VTABLE_QUEUE: u32 = 0x0108_5864;
const VTABLE_QUEUE_BASE: u32 = 0x0108_5884;
/// The vector constructor (`00ec782f`) and destructor (`00ec5fce`) iterators, the node's
/// constructor (`008caae0`), its empty destructor (`00483710`) and the message's copy
/// constructor (`008caa70`).
const VECTOR_CONSTRUCT: u32 = 0x00ec_782f;
const VECTOR_DESTRUCT: u32 = 0x00ec_5fce;
const NODE_NEW: u32 = 0x008c_aae0;
const NODE_DROP: u32 = 0x0048_3710;
const MESSAGE_COPY: u32 = 0x008c_aa70;
/// The pool's lock word (+4), free list (+8) and nodes (+0xc: 0x1000 of 0x10 bytes, each with its
/// next link at +0xc).
const LOCK: u32 = 4;
const FREE: u32 = 8;
const NODES: u32 = 0xc;
const NODE_COUNT: u32 = 0x1000;
const NODE_SIZE: u32 = 0x10;
const NEXT: u32 = 0xc;

// Typed from 008ca350
/// The message pool's destructor (unnamed in the engine map): its vtable back, the nodes
/// destroyed, then its base.
pub fn pool_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_POOL);
    e.call(
        VECTOR_DESTRUCT,
        &[word_addr(this, NODES), NODE_SIZE, NODE_COUNT, NODE_DROP],
    );
    typed_call!(FAMILY, 0x008c_a3c0, pool_base_drop(e, this));
}

// Typed from 008ca3c0
/// The message pool base's destructor (unnamed in the engine map): its vtable back.
pub fn pool_base_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_POOL_BASE);
}

// Typed from 008ca3e0
/// The message pool base's scalar deleting destructor (unnamed in the engine map). Returns `this`.
pub fn pool_base_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_a3c0, pool_base_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008ca410
/// The message pool's scalar deleting destructor (unnamed in the engine map). Returns `this`.
pub fn pool_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_a350, pool_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008ca440
/// `BSTCommonLLMessageQueue<MobileObjectMessage>`'s constructor (unnamed in the engine map): the
/// queue base, the vtable, the pool (+8), an empty list (+0xc) and its tail link pointing at the
/// head. Returns `this`.
pub fn common_queue_new(e: &mut Engine, this: Ptr, pool: Ptr) -> Ptr {
    typed_call!(FAMILY, 0x008c_a740, queue_new(e, this));
    set_word(e, this, 0, VTABLE_COMMON_QUEUE);
    set_word(e, this, 8, pool.addr());
    set_word(e, this, 0xc, 0);
    set_word(e, this, 0x10, word_addr(this, 0xc));
    this
}

// Typed from 008ca480
/// `BSTCommonLLMessageQueue<MobileObjectMessage>`'s destructor (unnamed in the engine map): its
/// vtable back, every message popped (`TryPop`, `006ec390`) into one on the stack, then the queue
/// base.
pub fn common_queue_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_COMMON_QUEUE);
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_8190, end_message(e, message));
        while typed_call!(
            FAMILY,
            0x006e_c390,
            high_process::actor_pathing_queue_try_pop(e, this, message)
        ) {}
    });
    typed_call!(FAMILY, 0x008c_a500, queue_drop(e, this));
}

// Typed from 008ca500
/// The message queue's destructor (unnamed in the engine map): its vtable back, then its base.
pub fn queue_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_QUEUE);
    typed_call!(FAMILY, 0x008c_a520, queue_base_drop(e, this));
}

// Typed from 008ca520
/// The message queue base's destructor (unnamed in the engine map): its vtable back.
pub fn queue_base_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_QUEUE_BASE);
}

// Typed from 008ca540
/// The message queue's scalar deleting destructor (unnamed in the engine map). Returns `this`.
pub fn queue_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_a500, queue_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008ca570
/// `BSTMessageQueue<MobileObjectMessage>`'s scalar deleting destructor: the queue base's
/// destructor, then `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn queue_base_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_a520, queue_base_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008ca5a0
/// `BSTCommonLLMessageQueue<MobileObjectMessage>::DoTryPush`: a node taken from the pool (+8) with
/// a copy of `message`, linked at the tail (the tail link reset to the head when the list is
/// empty). False with no pool or no free node.
pub fn try_push(e: &mut Engine, this: Ptr, message: Ptr) -> bool {
    let pool = word(e, this, 8);
    if pool == 0 {
        return false;
    }
    e.with_stack(8, |e, out| {
        if !typed_call!(
            FAMILY,
            0x008c_a7c0,
            pool_allocate(e, Ptr::new(pool), out, message)
        ) {
            return false;
        }
        let node = e.mem.u32(out.addr());
        if word(e, this, 0xc) == 0 {
            set_word(e, this, 0x10, word_addr(this, 0xc));
        }
        let tail = word(e, this, 0x10);
        e.mem.set_u32(tail, node);
        e.mem.set_u32(node.wrapping_add(NEXT), 0);
        set_word(e, this, 0x10, node.wrapping_add(NEXT));
        true
    })
}

// Typed from 008ca620
/// `BSTCommonLLMessageQueue<MobileObjectMessage>::DoTryPop`: the first node's message copied to
/// `out`, the node unlinked and given back to the pool (+8). False for an empty list.
pub fn try_pop(e: &mut Engine, this: Ptr, out: Ptr) -> bool {
    let node = word(e, this, 0xc);
    if node == 0 {
        return false;
    }
    let source = typed_call!(leaf::FAMILY, 0x0068_15c0, leaf::same_word(e, node));
    e.call(MESSAGE_COPY, &[out.addr(), source]);
    let next = e.mem.u32(node.wrapping_add(NEXT));
    set_word(e, this, 0xc, next);
    let pool = Ptr::new(word(e, this, 8));
    e.with_stack(4, |e, slot| {
        e.mem.set_u32(slot.addr(), node);
        typed_call!(FAMILY, 0x008c_a770, pool_release(e, pool, slot));
    });
    true
}

// Typed from 008ca680
/// The message pool's constructor (unnamed in the engine map): the base, the vtable, the 0x1000
/// nodes constructed and linked into the free list. Returns `this`.
pub fn pool_new(e: &mut Engine, this: Ptr) -> Ptr {
    typed_call!(FAMILY, 0x008c_a800, pool_base_new(e, this));
    set_word(e, this, 0, VTABLE_POOL);
    e.call(
        VECTOR_CONSTRUCT,
        &[
            word_addr(this, NODES),
            NODE_SIZE,
            NODE_COUNT,
            NODE_NEW,
            NODE_DROP,
        ],
    );
    typed_call!(
        FAMILY,
        0x008c_a830,
        pool_link(e, this, NODE_COUNT, at(this, NODES))
    );
    this
}

// Typed from 008ca710
/// `BSTCommonLLMessageQueue<MobileObjectMessage>`'s scalar deleting destructor: [`common_queue_drop`],
/// then `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn common_queue_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_a480, common_queue_drop(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008ca740
/// The message queue's constructor (unnamed in the engine map): the base, the vtable and the word
/// at +4 cleared. Returns `this`.
pub fn queue_new(e: &mut Engine, this: Ptr) -> Ptr {
    typed_call!(FAMILY, 0x008c_a7a0, queue_base_new(e, this));
    set_word(e, this, 0, VTABLE_QUEUE);
    set_word(e, this, 4, 0);
    this
}

// Typed from 008ca770
/// A node given back to the pool (unnamed in the engine map): its (empty) destructor, then pushed
/// on the free list, which clears `*slot`.
pub fn pool_release(e: &mut Engine, this: Ptr, slot: Ptr) {
    let node = e.mem.u32(slot.addr());
    typed_call!(
        dispatch::FAMILY,
        0x0048_3710,
        dispatch::refs::nothing_1(e, node)
    );
    typed_call!(FAMILY, 0x008c_a8d0, pool_push(e, this, slot));
}

// Typed from 008ca7a0
/// The message queue base's constructor (unnamed in the engine map): its vtable. Returns `this`.
pub fn queue_base_new(e: &mut Engine, this: Ptr) -> Ptr {
    set_word(e, this, 0, VTABLE_QUEUE_BASE);
    this
}

// Typed from 008ca7c0
/// `BSTFreeList<MobileObjectMessage>::Allocate`: a free node popped into `*out` and, if there was
/// one, a copy of `message` constructed in it. False when the pool is used up.
pub fn pool_allocate(e: &mut Engine, this: Ptr, out: Ptr, message: Ptr) -> bool {
    if !typed_call!(FAMILY, 0x008c_a940, pool_pop(e, this, out)) {
        return false;
    }
    let node = Ptr::new(e.mem.u32(out.addr()));
    typed_call!(FAMILY, 0x008c_a9e0, construct_copy(e, node, message));
    true
}

// Typed from 008ca800
/// The message pool base's constructor (unnamed in the engine map): its vtable, the lock word and
/// the free list cleared. Returns `this`.
pub fn pool_base_new(e: &mut Engine, this: Ptr) -> Ptr {
    set_word(e, this, 0, VTABLE_POOL_BASE);
    set_word(e, this, LOCK, 0);
    set_word(e, this, FREE, 0);
    this
}

/// The pool's lock taken: the compare-exchange of its lock word from 0 to 1 (`0043b460`) until it
/// succeeds, then the empty debug check (`0040fbe0`).
fn lock(e: &mut Engine, this: Ptr) {
    while typed_call!(
        dispatch::FAMILY,
        0x0043_b460,
        dispatch::refs::compare_exchange(e, at(this, LOCK), 0, 1)
    ) != 0
    {}
    typed_call!(leaf::FAMILY, 0x0040_fbe0, leaf::nothing(e));
}

/// The pool's lock given back: the debug check, then the compare-exchange from 1 to 0.
fn unlock(e: &mut Engine, this: Ptr) {
    typed_call!(leaf::FAMILY, 0x0040_fbe0, leaf::nothing(e));
    typed_call!(
        dispatch::FAMILY,
        0x0043_b460,
        dispatch::refs::compare_exchange(e, at(this, LOCK), 1, 0)
    );
}

// Typed from 008ca830
/// The free list made of `count` nodes at `array` (unnamed in the engine map): the array as the
/// head, then under the lock each node's next link set to the following node and the last one's
/// cleared.
pub fn pool_link(e: &mut Engine, this: Ptr, count: u32, array: Ptr) {
    set_word(e, this, FREE, array.addr());
    lock(e, this);
    let mut node = array.addr();
    let mut index = 0u32;
    while index < count.wrapping_sub(1) {
        e.mem
            .set_u32(node.wrapping_add(NEXT), node.wrapping_add(NODE_SIZE));
        index += 1;
        node = node.wrapping_add(NODE_SIZE);
    }
    e.mem.set_u32(node.wrapping_add(NEXT), 0);
    unlock(e, this);
}

// Typed from 008ca8d0
/// The node `*slot` pushed on the free list under the lock, and `*slot` cleared (unnamed in the
/// engine map).
pub fn pool_push(e: &mut Engine, this: Ptr, slot: Ptr) {
    lock(e, this);
    let node = e.mem.u32(slot.addr());
    let head = word(e, this, FREE);
    e.mem.set_u32(node.wrapping_add(NEXT), head);
    set_word(e, this, FREE, node);
    e.mem.set_u32(slot.addr(), 0);
    unlock(e, this);
}

// Typed from 008ca940
/// The first free node popped under the lock into `*out`, its next link cleared; 0 in `*out` and
/// false when the list is empty (unnamed in the engine map).
pub fn pool_pop(e: &mut Engine, this: Ptr, out: Ptr) -> bool {
    lock(e, this);
    let head = word(e, this, FREE);
    let found = head != 0;
    if found {
        e.mem.set_u32(out.addr(), head);
        let next = e.mem.u32(head.wrapping_add(NEXT));
        set_word(e, this, FREE, next);
        e.mem.set_u32(head.wrapping_add(NEXT), 0);
    } else {
        e.mem.set_u32(out.addr(), 0);
    }
    unlock(e, this);
    found
}

// Typed from 008ca9e0
/// A copy of the message `message` constructed in the node `this` (unnamed in the engine map): the
/// node's (empty) destructor, placement `operator new` of 0xc bytes and, for an address, the
/// copy constructor. Returns the message, or null.
pub fn construct_copy(e: &mut Engine, this: Ptr, message: Ptr) -> Ptr {
    typed_call!(
        dispatch::FAMILY,
        0x0048_3710,
        dispatch::refs::nothing_1(e, this.addr())
    );
    let place = typed_call!(
        pathing::FAMILY,
        0x006e_6da0,
        pathing::placement_new::placement_new(e, 0xc, this.addr())
    );
    if place == 0 {
        return Ptr::NULL;
    }
    e.call(MESSAGE_COPY, &[place, message.addr()]).ptr()
}

/// The tasklets embedded in `AITaskManager`: detection (+0), animation (+0x40), package update
/// (+0x78), actor update (+0xbc), actors script (+0xf8) and movement (+0x138), and the message
/// pool they share (+0x174).
const ANIMATION: u32 = 0x40;
const PACKAGE: u32 = 0x78;
const ACTOR_UPDATE: u32 = 0xbc;
const SCRIPT: u32 = 0xf8;
const MOVEMENT: u32 = 0x138;
const POOL: u32 = 0x174;

// Typed from 008c9330
/// `AITaskManager::AITaskManager`: the six tasklets constructed over the shared pool (+0x174), the
/// pool, and the parallel pass byte cleared. Returns `this`.
pub fn manager_new(e: &mut Engine, this: Ptr) -> Ptr {
    let pool = word_addr(this, POOL);
    typed_call!(
        FAMILY,
        0x008c_82a0,
        ai_task_manager::detection_task_data_new(e, this, pool)
    );
    typed_call!(
        FAMILY,
        0x008c_8830,
        ai_task_manager::animation_task_data_new(e, at(this, ANIMATION), pool)
    );
    typed_call!(
        FAMILY,
        0x008c_8ae0,
        ai_task_manager::package_update_task_data_new(e, at(this, PACKAGE), pool)
    );
    typed_call!(
        FAMILY,
        0x008c_89a0,
        ai_task_manager::actor_update_task_data_new(e, at(this, ACTOR_UPDATE), pool)
    );
    typed_call!(
        FAMILY,
        0x008c_9020,
        ai_task_manager::actors_script_task_data_new(e, at(this, SCRIPT), pool)
    );
    typed_call!(
        FAMILY,
        0x008c_9170,
        ai_task_manager::movement_task_data_new(e, at(this, MOVEMENT), pool)
    );
    typed_call!(FAMILY, 0x008c_a680, pool_new(e, Ptr::new(pool)));
    e.mem.set_u8(word_addr(this, PARALLEL), 0);
    this
}

// Typed from 008c9430
/// `AITaskManager`'s destructor: the pool, then the six tasklets in the reverse order.
pub fn manager_drop(e: &mut Engine, this: Ptr) {
    typed_call!(FAMILY, 0x008c_a350, pool_drop(e, at(this, POOL)));
    typed_call!(
        FAMILY,
        0x008c_91d0,
        ai_task_manager::drop_movement_task_data(e, at(this, MOVEMENT))
    );
    typed_call!(
        FAMILY,
        0x008c_9080,
        ai_task_manager::drop_actors_script_task_data(e, at(this, SCRIPT))
    );
    typed_call!(
        FAMILY,
        0x008c_8a00,
        ai_task_manager::drop_actor_update_task_data(e, at(this, ACTOR_UPDATE))
    );
    typed_call!(
        FAMILY,
        0x008c_8b50,
        ai_task_manager::drop_package_update_task_data(e, at(this, PACKAGE))
    );
    typed_call!(
        FAMILY,
        0x008c_8890,
        ai_task_manager::drop_animation_task_data(e, at(this, ANIMATION))
    );
    typed_call!(
        FAMILY,
        0x008c_8430,
        ai_task_manager::drop_detection_task_data(e, this)
    );
}

/// The scheduling's settings: worker threads on (`011dfb68`), the detection and movement tasklets
/// off (`011dfc70`, `011dfb88`) (bytes), and the split update (`011c3ea4`, a word: 1 when the
/// animation and actor update tasklets run), the interface's setting (`011d10d4`); the byte that
/// says the threads are still to be made (`011a34e7`), the actor packages' byte (`011f1220`) and
/// the process lists (`011e0e80`).
const SETTING_THREADED: u32 = 0x011d_fb68;
const SETTING_NO_DETECTION: u32 = 0x011d_fc70;
const SETTING_NO_MOVEMENT: u32 = 0x011d_fb88;
const SETTING_SPLIT_UPDATE: u32 = 0x011c_3ea4;
const SETTING_INTERFACE: u32 = 0x011d_10d4;
const THREADS_TO_MAKE: u32 = 0x011a_34e7;
const ACTOR_PACKAGES_ACTIVE: u32 = 0x011f_1220;
const PROCESS_LISTS: u32 = 0x011e_0e80;
/// The process lists' actor list (`00717e50`).
const ACTOR_LIST: u32 = 0x0071_7e50;

/// A byte setting's value (`00408d60`, then the byte it points at).
fn setting_byte(e: &mut Engine, setting: u32) -> u8 {
    let data = typed_call!(
        game_update::FAMILY,
        0x0040_8d60,
        game_update::readers::setting_byte(e, setting)
    );
    e.mem.u8(data)
}

/// A word setting's value (`0043d4d0`, then the word it points at).
fn setting_value(e: &mut Engine, setting: u32) -> i32 {
    let data = typed_call!(
        multibound::FAMILY,
        0x0043_d4d0,
        multibound::getters::setting_value(e, Ptr::new(setting))
    );
    e.mem.u32(data).cast_signed()
}

/// The process lists' actor list.
fn actor_list(e: &mut Engine) -> u32 {
    e.call(ACTOR_LIST, &[PROCESS_LISTS]).u32()
}

/// The actor list's count (`005be5c0`, level 0).
fn actor_count(e: &mut Engine) -> u32 {
    let list = actor_list(e);
    typed_call!(
        process::FAMILY,
        0x005b_e5c0,
        process::array::level_tail(e, Ptr::new(list), 0)
    )
}

/// The actor list's entry `index` (`00968670`).
fn actor_at(e: &mut Engine, index: u32) -> u32 {
    let list = actor_list(e);
    typed_call!(
        dispatch::FAMILY,
        0x0096_8670,
        dispatch::refs::array_item(e, Ptr::new(list), index)
    )
}

/// A count message built on the stack and pushed on `tasklet`.
fn push_count(e: &mut Engine, tasklet: Ptr, count: u32) {
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_9a20, count_message(e, message, count));
        typed_call!(FAMILY, 0x008c_a010, push_message(e, tasklet, message));
    });
}

/// A mob message for the actor at `index` built on the stack and pushed on `tasklet`.
fn push_mob(e: &mut Engine, tasklet: Ptr, index: u32) {
    let actor = actor_at(e, index);
    e.with_stack(12, |e, message| {
        typed_call!(FAMILY, 0x008c_9a50, mob_message(e, message, actor));
        typed_call!(FAMILY, 0x008c_a010, push_message(e, tasklet, message));
    });
}

/// An end message pushed on `tasklet`.
fn push_end(e: &mut Engine, tasklet: Ptr) {
    typed_call!(FAMILY, 0x008c_a040, push_end_message(e, tasklet));
}

/// `tasklet` put on the workers' ring.
fn ring_add(e: &mut Engine, tasklet: Ptr) {
    typed_call!(
        FAMILY,
        0x008c_9a80,
        enqueue(e, Ptr::new(TASK_RING), tasklet.addr())
    );
}

/// `tasklet` run here to its end.
fn run_here(e: &mut Engine, tasklet: Ptr) {
    typed_call!(FAMILY, 0x008c_8240, run_to_completion(e, tasklet, 0));
}

// Typed from 008c94e0
/// `AITaskManager::Process`: the worker threads made once (processors 1, 3 and 5, with threads on);
/// with the actor packages on and actors in the list, a count message, one mob message per actor
/// and an end message to each tasklet that takes part (detection and movement unless their
/// settings turn them off, animation and actor update only for split update 1), then either the
/// tasklets on the workers' ring and the workers released and signalled, or each run here. With
/// split update 1, the interface's setting handed to `007034c0` and `00703490` called.
pub fn manager_process(e: &mut Engine, this: Ptr) {
    if e.mem.u8(THREADS_TO_MAKE) != 0 {
        if setting_byte(e, SETTING_THREADED) != 0 {
            for processor in [1, 3, 5] {
                typed_call!(
                    FAMILY,
                    0x008c_9ae0,
                    add_thread(e, Ptr::new(THREAD_MANAGER), processor)
                );
            }
        }
        e.mem.set_u8(THREADS_TO_MAKE, 0);
    }
    if e.mem.u8(ACTOR_PACKAGES_ACTIVE) != 0 && actor_count(e) > 0 {
        let count = actor_count(e);
        let detection = this;
        let animation = at(this, ANIMATION);
        let package = at(this, PACKAGE);
        let actor_update = at(this, ACTOR_UPDATE);
        let script = at(this, SCRIPT);
        let movement = at(this, MOVEMENT);

        if setting_byte(e, SETTING_NO_DETECTION) == 0 {
            push_count(e, detection, count);
        }
        push_count(e, package, count);
        if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
            push_count(e, actor_update, count);
            push_count(e, animation, count);
        }
        push_count(e, script, count);
        if setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
            push_count(e, movement, count);
        }

        let mut index = 0u32;
        loop {
            if setting_byte(e, SETTING_NO_DETECTION) == 0 {
                push_mob(e, detection, index);
            }
            push_mob(e, package, index);
            if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
                push_mob(e, actor_update, index);
                push_mob(e, animation, index);
            }
            push_mob(e, script, index);
            if setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
                push_mob(e, movement, index);
            }
            index = index.wrapping_add(1);
            if index >= actor_count(e) {
                break;
            }
        }

        if setting_byte(e, SETTING_NO_DETECTION) == 0 {
            push_end(e, detection);
        }
        push_end(e, package);
        if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
            push_end(e, animation);
            push_end(e, actor_update);
        }
        push_end(e, script);
        if setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
            push_end(e, movement);
        }

        if setting_byte(e, SETTING_THREADED) != 0 {
            if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
                ring_add(e, actor_update);
            }
            ring_add(e, package);
            ring_add(e, script);
            if setting_byte(e, SETTING_NO_DETECTION) == 0 {
                ring_add(e, detection);
            }
            if setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
                ring_add(e, movement);
                ring_add(e, animation);
            }
            typed_call!(
                FAMILY,
                0x008c_9f70,
                release_all(e, Ptr::new(THREAD_MANAGER))
            );
            typed_call!(FAMILY, 0x008c_9fd0, signal_all(e, Ptr::new(THREAD_MANAGER)));
        } else {
            if setting_byte(e, SETTING_NO_DETECTION) == 0 {
                run_here(e, detection);
            }
            run_here(e, package);
            run_here(e, script);
            if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
                run_here(e, animation);
                run_here(e, actor_update);
            }
            if setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
                run_here(e, movement);
            }
        }
    }
    if setting_value(e, SETTING_SPLIT_UPDATE) == 1 {
        let value = setting_value(e, SETTING_INTERFACE).cast_unsigned();
        typed_call!(
            interface::FAMILY,
            0x0070_34c0,
            interface::interface_cpp::fn_007034c0(e, value)
        );
        typed_call!(
            interface::FAMILY,
            0x0070_3490,
            interface::interface_cpp::fn_00703490(e)
        );
    }
}

// Typed from 008ca070
/// The second, parallel pass for the detection and movement tasklets (unnamed in the engine map):
/// only with split update 1, at least one of their settings on, the actor packages on and actors
/// in the list; a count message, one mob message per actor (the count read once) and an end
/// message to each that is on, then either both on the workers' ring, thread 2 released and the
/// manager's parallel pass byte set (threads on), or each run here.
pub fn manager_process_parallel(e: &mut Engine, this: Ptr) {
    if setting_value(e, SETTING_SPLIT_UPDATE) != 1 {
        return;
    }
    if setting_byte(e, SETTING_NO_DETECTION) == 0 && setting_byte(e, SETTING_NO_MOVEMENT) == 0 {
        return;
    }
    if e.mem.u8(ACTOR_PACKAGES_ACTIVE) == 0 || actor_count(e) == 0 {
        return;
    }
    let count = actor_count(e);
    let detection = this;
    let movement = at(this, MOVEMENT);
    if setting_byte(e, SETTING_NO_DETECTION) != 0 {
        push_count(e, detection, count);
    }
    if setting_byte(e, SETTING_NO_MOVEMENT) != 0 {
        push_count(e, movement, count);
    }
    let mut index = 0u32;
    while index < count {
        if setting_byte(e, SETTING_NO_DETECTION) != 0 {
            push_mob(e, detection, index);
        }
        if setting_byte(e, SETTING_NO_MOVEMENT) != 0 {
            push_mob(e, movement, index);
        }
        index += 1;
    }
    if setting_byte(e, SETTING_NO_DETECTION) != 0 {
        push_end(e, detection);
    }
    if setting_byte(e, SETTING_NO_MOVEMENT) != 0 {
        push_end(e, movement);
    }
    if setting_byte(e, SETTING_THREADED) != 0 {
        if setting_byte(e, SETTING_NO_DETECTION) != 0 {
            ring_add(e, detection);
        }
        if setting_byte(e, SETTING_NO_MOVEMENT) != 0 {
            ring_add(e, movement);
        }
        typed_call!(
            FAMILY,
            0x008c_a2e0,
            release_thread(e, Ptr::new(THREAD_MANAGER), 2)
        );
        e.mem.set_u8(word_addr(this, PARALLEL), 1);
    } else {
        if setting_byte(e, SETTING_NO_DETECTION) != 0 {
            run_here(e, detection);
        }
        if setting_byte(e, SETTING_NO_MOVEMENT) != 0 {
            run_here(e, movement);
        }
    }
}
