// SPDX-License-Identifier: GPL-3.0-only
//! `HighProcess::HighProcess`, the constructor of the process class from the Xbox PDB source unit
//! `highprocess`. The field names and offsets are the Xbox PDB's (the PC offsets equal them), as the
//! translation in `engine-fallout-ai`'s `highprocess.rs` checked.

use crate::{animation, crt, game_update, pathing, scene};
use engine_core::ptr::Ptr;
use engine_core::typed::leaf;
use engine_core::x87::x87_quiet_bits;
use engine_core::{typed_call, Engine};

/// `MiddleHighProcess`'s constructor (`00913fe0`) and `HighProcess`'s vtable (`01087864`).
const BASE_CONSTRUCTOR: u32 = 0x0091_3fe0;
const VTABLE: u32 = 0x0108_7864;
/// `BSSimpleList`'s constructor (`0096a2d0`), the vector constructor iterator (`00ec782f`), the
/// `NiPointer<KFModel>` constructor (`008d98c0`), destructor (`0044b030`) and assignment
/// (`0044b070`), the setter of the word at +0x28 (`0061cc40`) and `GetRandomBetween` (`006465f0`).
const LIST_CONSTRUCTOR: u32 = 0x0096_a2d0;
const VECTOR_CONSTRUCT: u32 = 0x00ec_782f;
const KF_MODEL_POINTER_CONSTRUCTOR: u32 = 0x008d_98c0;
const KF_MODEL_POINTER_DESTRUCTOR: u32 = 0x0044_b030;
const KF_MODEL_POINTER_SET: u32 = 0x0044_b070;
const STORE_WORD_AT_0X28: u32 = 0x0061_cc40;
const RANDOM_BETWEEN: u32 = 0x0064_65f0;
/// The element constructors and destructors the vector constructor iterator is handed: the sound
/// handle's (`0041a250`, `00483710`) and the `NiPointer<TESIdleForm>`'s (`006694e0`, `0045cec0`).
const SOUND_HANDLE_CONSTRUCTOR: u32 = 0x0041_a250;
const SOUND_HANDLE_DESTRUCTOR: u32 = 0x0048_3710;
const IDLE_POINTER_CONSTRUCTOR: u32 = 0x0066_94e0;
const IDLE_POINTER_DESTRUCTOR: u32 = 0x0045_cec0;
/// The game settings the two random timers are drawn between, and the one the clear-talk-to-list
/// timer starts at.
const IDLE_CHATTER_FIRST: u32 = 0x011c_d008;
const IDLE_CHATTER_SECOND: u32 = 0x011c_d18c;
const CHECK_TO_TALK_FIRST: u32 = 0x011c_d328;
const CHECK_TO_TALK_SECOND: u32 = 0x011c_d038;
const CLEAR_TALK_TO_LIST: u32 = 0x011c_dcd8;
/// The globals copied in: the default weapon position (three words), the breath timer, the
/// head-track timer and the running detection counter.
const DEFAULT_WEAPON_POSITION: u32 = 0x011f_426c;
const DEFAULT_BREATH_TIMER: u32 = 0x0101_7868;
const DEFAULT_HEAD_TRACK_TIMER: u32 = 0x0101_2054;
const DETECTION_COUNTER: u32 = 0x011e_01e0;

/// 0.0 and 1.0 as the x87 stores them (`fldz`, `fld1`).
const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;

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

/// `value` stored as the half word at `this + offset`.
#[inline]
fn set_half(e: &mut Engine, this: Ptr, offset: u32, value: u16) {
    e.mem.set_u16(this.addr().wrapping_add(offset), value);
}

/// `value` stored as the byte at `this + offset`.
#[inline]
fn set_byte(e: &mut Engine, this: Ptr, offset: u32, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(offset), value);
}

/// The float at `address` moved through the x87 (`fld`, `fstp`): a signalling NaN comes out quiet.
#[inline]
fn float_at(e: &Engine, address: u32) -> u32 {
    x87_quiet_bits(e.mem.u32(address))
}

/// A float game setting's value, through the x87 (`00403e20`, then `fld`).
fn setting(e: &mut Engine, setting: u32) -> u32 {
    let at = typed_call!(
        game_update::FAMILY,
        0x0040_3e20,
        game_update::readers::setting_float(e, setting)
    );
    float_at(e, at)
}

/// `GetRandomBetween(*first, *second)` as the constructor calls it: the second setting read
/// first, then the first, then the call; its ST0 result stored as a float.
fn random_between_settings(e: &mut Engine, first: u32, second: u32) -> u32 {
    let high = setting(e, second);
    let low = setting(e, first);
    e.call(RANDOM_BETWEEN, &[low, high]).f32().to_bits()
}

/// An `NiPointer`'s constructor (`00633c90`) from null on `this + offset`.
fn pointer_init(e: &mut Engine, this: Ptr, offset: u32) {
    typed_call!(
        animation::FAMILY,
        0x0063_3c90,
        animation::queued::pointer_init(e, Ptr::new(this.addr().wrapping_add(offset)), Ptr::NULL)
    );
}

/// An `NiPointer`'s assignment (`0066b0d0`) of null to `this + offset`.
fn pointer_clear(e: &mut Engine, this: Ptr, offset: u32) {
    typed_call!(
        scene::FAMILY,
        0x0066_b0d0,
        scene::helpers::pointer_assign(e, Ptr::new(this.addr().wrapping_add(offset)), Ptr::NULL)
    );
}

/// A path holder's constructor (`006ebf60`) from null on `this + offset`.
fn holder_init(e: &mut Engine, this: Ptr, offset: u32) {
    typed_call!(
        pathing::FAMILY,
        0x006e_bf60,
        pathing::path_holders::holder_new(e, Ptr::new(this.addr().wrapping_add(offset)), 0)
    );
}

/// `BSSimpleList`'s constructor on `this + offset`.
fn list_init(e: &mut Engine, this: Ptr, offset: u32) {
    e.call(LIST_CONSTRUCTOR, &[this.addr().wrapping_add(offset)]);
}

/// The vector constructor iterator over two elements of `size` bytes at `this + offset`.
fn construct_pair(e: &mut Engine, this: Ptr, offset: u32, size: u32, new: u32, drop: u32) {
    e.call(
        VECTOR_CONSTRUCT,
        &[this.addr().wrapping_add(offset), size, 2, new, drop],
    );
}

/// A new 8-byte `BSSimpleList` (`operator new`, then its constructor), or null when the allocation
/// fails.
fn new_list(e: &mut Engine) -> u32 {
    let list = typed_call!(crt::FAMILY, 0x0040_1000, crt::crt_a::operator_new(e, 8));
    if list.is_null() {
        return 0;
    }
    e.call(LIST_CONSTRUCTOR, &[list.addr()]).u32()
}

// Typed from 008d7510
/// `HighProcess::HighProcess`: the `MiddleHighProcess` base, the vtable, the embedded lists, arrays
/// and pointers constructed, the five detection lists allocated, the two random timers drawn from
/// game settings and every other field set to its starting value. The detection counter global is
/// read and advanced, and the process keeps that value modulo 12. The exception unwinding that
/// destroys the built sub-objects when a constructor throws is not part of it. Returns `this`.
pub fn high_process_new(e: &mut Engine, this: Ptr) -> Ptr {
    e.call(BASE_CONSTRUCTOR, &[this.addr()]);
    set_word(e, this, 0, VTABLE);
    // The `StartCombatStates` lists: AggroList, GroupsToHelpList, TargetToAddList, SpectatorList.
    for offset in [0x274, 0x27c, 0x284, 0x28c] {
        list_init(e, this, offset);
    }
    typed_call!(
        leaf::FAMILY,
        0x0068_15c0,
        leaf::same_word(e, this.addr().wrapping_add(0x300))
    );
    construct_pair(
        e,
        this,
        0x314,
        0x0c,
        SOUND_HANDLE_CONSTRUCTOR,
        SOUND_HANDLE_DESTRUCTOR,
    );
    construct_pair(
        e,
        this,
        0x354,
        4,
        IDLE_POINTER_CONSTRUCTOR,
        IDLE_POINTER_DESTRUCTOR,
    );
    construct_pair(
        e,
        this,
        0x35c,
        4,
        KF_MODEL_POINTER_CONSTRUCTOR,
        KF_MODEL_POINTER_DESTRUCTOR,
    );
    pointer_init(e, this, 0x380);
    list_init(e, this, 0x38c);
    list_init(e, this, 0x394);
    pointer_init(e, this, 0x434);
    pointer_init(e, this, 0x45c);
    pointer_init(e, this, 0x460);
    holder_init(e, this, 0x464);
    holder_init(e, this, 0x468);

    set_word(e, this, 0x0b4, u32::MAX); // iHourPackageEvaluated
    set_word(e, this, 0x2cc, 0); // pNode
    for offset in [0x2d0, 0x2d4, 0x2b4, 0x2f8, 0x294] {
        // fDelayTimer, fDistanceMoved, fPackageEvalTimer, fDetectionTimer, fDetectListTimer
        set_word(e, this, offset, ZERO);
    }
    set_half(e, this, 0x2fc, u16::MAX); // iLastDetection
    set_word(e, this, 0x2a4, 0); // plastDetected
    set_word(e, this, 0x2e4, 0); // pBoneLOD
    set_word(e, this, 0x2e8, 0xffff_fffe); // iLastBoneLOD
    set_half(e, this, 0x2ec, u16::MAX); // sAnimAction
    set_word(e, this, 0x2f0, 0); // pAnimSeq
    set_byte(e, this, 0x2f4, 0); // bAutomaticFireAtLeastOne
    set_word(e, this, 0x30c, 0); // pGreetActor
    set_byte(e, this, 0x2c6, 0); // bCheckDeadTalk
    set_byte(e, this, 0x444, 0); // bPlantedExplosive
                                 // WeaponLastPos (+0x300): the three words of the default weapon position.
    for i in 0..3 {
        let value = e.mem.u32(DEFAULT_WEAPON_POSITION + 4 * i);
        set_word(e, this, 0x300 + 4 * i, value);
    }
    set_word(e, this, 0x310, ZERO); // fSoundDelay
    set_byte(e, this, 0x32c, 0); // bGreetingFlag
    set_word(e, this, 0x330, ZERO); // fGreetingTimer
    set_byte(e, this, 0x340, 1); // bHeadTrack
    set_byte(e, this, 0x349, 0); // bWeaponAlertDrawn
    set_word(e, this, 0x368, 0); // pGreetTopic
    set_word(e, this, 0x334, ONE); // fIdleTimer
    set_byte(e, this, 0x364, 0); // bDialoguewithPlayer
    set_byte(e, this, 0x374, 0); // bContinuingPackageforPC
    for offset in [0x34c, 0x338, 0x2e0, 0x2bc, 0x2b8] {
        // fAwarePlayerTimer, fDetectGreetTimer, fEvaluateAcquireTimer, fHoldAttackTimer,
        // fUseItemTimer
        set_word(e, this, offset, ZERO);
    }
    set_half(e, this, 0x2c0, 0); // sShotsFired
    set_half(e, this, 0x2c2, u16::MAX); // sShotsToFire
    set_half(e, this, 0x2c4, 0); // sBurstsFired
                                 // pDetectedActorList, pLastSpokeToList, pThreadDetectList, pActorsWhoDetectMeList,
                                 // pTempActorsWhoDetectMeList.
    for offset in [0x25c, 0x264, 0x268, 0x260, 0x26c] {
        let list = new_list(e);
        set_word(e, this, offset, list);
    }
    let breath = float_at(e, DEFAULT_BREATH_TIMER);
    set_word(e, this, 0x33c, breath); // fBreathTimer
    for offset in [0x2a8, 0x2d8, 0x344] {
        // fTalkTimer, fTurnTime, fVoiceTimer
        set_word(e, this, offset, ZERO);
    }
    set_byte(e, this, 0x2dc, 0); // cLastTurnDir
    set_word(e, this, 0x3e8, 1); // eFadeState
    set_word(e, this, 0x3ec, ZERO); // fFadeAlpha
    set_word(e, this, 0x2b0, ONE); // fMaxAlpha
    set_word(e, this, 0x3f0, 0); // pTeleportFadeRef
    set_word(e, this, 0x3f4, 0); // pMoveToFadeStruct
    set_byte(e, this, 0x375, 0); // bActivateAnim
    set_word(e, this, 0x378, ZERO); // fScriptPackageEndTime
    let timer = random_between_settings(e, IDLE_CHATTER_FIRST, IDLE_CHATTER_SECOND);
    set_word(e, this, 0x298, timer); // fIdleChatterTimer
    let timer = random_between_settings(e, CHECK_TO_TALK_FIRST, CHECK_TO_TALK_SECOND);
    set_word(e, this, 0x2c8, timer); // fCheckToTalkTimer
    set_word(e, this, 0x37c, ZERO); // fHealthBarAlphaValue
    set_word(e, this, 0x384, ONE); // fActorHealthPercentage
    set_word(e, this, 0x388, ZERO); // fHealthBarEmittanceValue
    pointer_clear(e, this, 0x380);
    set_word(e, this, 0x39c, 0); // iNumberGuardsPersuing
    set_byte(e, this, 0x3a0, 0); // bStop
    set_word(e, this, 0x3a4, ZERO); // fReEquipArmorTimer
    set_byte(e, this, 0x3a8, 0); // bUnequippedArmorToSwim
    set_word(e, this, 0x3ac, u32::MAX); // iHasHealingSpell
    set_word(e, this, 0x3b0, u32::MAX); // iHasHealingPotion
    set_word(e, this, 0x3b4, 0); // pLeveledSpellList
    set_byte(e, this, 0x3b8, 0); // cLastTurn
    set_byte(e, this, 0x3b9, 0); // bCurrentlyReanimating
                                 // The six head-tracking targets (+0x3f8) and their flags (+0x410).
    for i in 0..6 {
        set_word(e, this, 0x3f8 + 4 * i, 0);
        set_byte(e, this, 0x410 + i, 0);
    }
    set_word(e, this, 0x41c, 0); // pLastTarget
    set_byte(e, this, 0x420, 0); // bForceRotate
    set_word(e, this, 0x3bc, ZERO); // fDetectionModifer
    set_word(e, this, 0x3c0, ZERO); // fDetectionModifierTimer
    set_byte(e, this, 0x29c, 0); // bSayGoodByePlayer
    set_word(e, this, 0x3cc, 0); // pLipSynicAnim
    set_byte(e, this, 0x3d0, 0); // bWaitingForLipFile
    set_word(e, this, 0x370, 0); // pDialogTarget
    set_byte(e, this, 0x2c7, 0); // bSkippedUpdate
    set_byte(e, this, 0x3d1, 0); // bLipFileFailed
    set_word(e, this, 0x3d4, 0); // pCurrentMuzzleFlash
    set_word(e, this, 0x424, 0); // ePostAnimActon
    for offset in [0x43c, 0x42c, 0x440] {
        // fRadiationTimer, fCachedActorHeight, fHighestRadiation
        set_word(e, this, offset, ZERO);
    }
    set_word(e, this, 0x428, 0); // pActorValueCache
    set_word(e, this, 0x350, 0); // pIdleToPlay
    set_word(e, this, 0x430, 2); // eSpecialIdleType
    pointer_clear(e, this, 0x354);
    pointer_clear(e, this, 0x358);
    e.call(KF_MODEL_POINTER_SET, &[this.addr().wrapping_add(0x35c), 0]);
    e.call(KF_MODEL_POINTER_SET, &[this.addr().wrapping_add(0x360), 0]);
    let head_track = float_at(e, DEFAULT_HEAD_TRACK_TIMER);
    set_word(e, this, 0x418, head_track); // fHeadTrackTargetTimer
    set_word(e, this, 0x370, 0); // pDialogTarget
    set_byte(e, this, 0x270, 0); // bEvaluateDetection
    set_byte(e, this, 0x29d, 0); // bProcessGreetSayTo
    set_byte(e, this, 0x348, 0); // bLipQuequed
    set_word(e, this, 0x3c4, ZERO); // fLightLevel
    set_word(e, this, 0x3c8, ZERO); // fLightLevelTimer
    set_byte(e, this, 0x445, 0); // bNeedTalkPlayer
    let take_back = float_at(e, DEFAULT_HEAD_TRACK_TIMER);
    set_word(e, this, 0x448, take_back); // fTakeBackTimer
                                         // iDetectionCounter: the counter's value, the counter advanced, then the value modulo 12.
    let counter = e.mem.u32(DETECTION_COUNTER);
    set_word(e, this, 0x3d8, counter);
    let next = e.mem.u32(DETECTION_COUNTER).wrapping_add(1);
    e.mem.set_u32(DETECTION_COUNTER, next);
    let share = word(e, this, 0x3d8) % 12;
    set_word(e, this, 0x3d8, share);
    set_word(e, this, 0x3dc, 0); // pActorsGeneratedDetectionEvent
    set_byte(e, this, 0x458, 0); // bHiding
    set_word(e, this, 0x44c, 0); // pListOfAvoidAreas
    set_word(e, this, 0x450, ZERO); // fAvoidWaitTimer
    set_byte(e, this, 0x3e0, 0); // bFinishingCombatPackage
    e.call(STORE_WORD_AT_0X28, &[this.addr(), 0]);
    set_byte(e, this, 0x459, 0); // bIsDoingSayTo
    set_word(e, this, 0x454, 0); // pSubtitleVoice
    set_word(e, this, 0x2ac, 0); // pPathLookAtTarget
    pointer_clear(e, this, 0x434);
    let clear_talk_to = setting(e, CLEAR_TALK_TO_LIST);
    set_word(e, this, 0x2a0, clear_talk_to); // fClearTalkToListTimer
    set_word(e, this, 0x3e4, 0); // m_pSayToDialogueTopic
    this
}
