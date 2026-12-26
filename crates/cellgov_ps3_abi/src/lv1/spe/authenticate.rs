//! Hypercall 99, `authenticate_program_segment`: the call that starts a
//! request on a type 1 SPE.
//!
//! The 4.93 kernel makes the call once for each segment of a SELF that it
//! loads.

use super::SPE_IRQ_CLASSES;

/// The handler of hypercall 99 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticateProgramSegmentHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `authenticate_program_segment` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 99 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes the checks of hypercall 138 in the same order: the
/// partition check, the flag test, the lookup of the id, and the SPE
/// type. An id that fails the lookup or the type check gets
/// [`AUTHENTICATE_PROGRAM_SEGMENT_NO_ENTRY_R3`]. The call function returns
/// the same r3 for an SPE that holds [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]. The
/// start method then makes these checks in this order. The first failure
/// is the answer:
/// 1. An SPE whose doubleword at +184 is
///    [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`] or
///    [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`] gets
///    [`AUTHENTICATE_PROGRAM_SEGMENT_WRONG_STATE_R3`]. An SPE that holds
///    another value than [`LOGICAL_SPE_TYPE_1_FLAGS`] there gets
///    0xFFFF8000.
/// 2. A failed read of the partition's `ss.laid` node gets
///    `LV1_CONDITION_NOT_SATISFIED` (-16), zero-extended.
/// 3. While the run lists are empty, a physical SPU that another part of
///    lv1 holds gets `LV1_BUSY` (-9), zero-extended.
///
/// A call that passes puts the SPE on a run list, and runs lv1's SPE
/// scheduler before it returns 0. While no other request holds the
/// physical SPU, the scheduler starts the SPE in the same call:
/// - The doubleword at +184 is [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`].
/// - The mask of each interrupt class is its entry of
///   [`SPE_START_INTERRUPT_MASKS`].
/// - The status doubleword of the shadow page is
///   [`LOGICAL_SPE_ENABLED_STATUS`].
/// - The completion code, the completion error and the completion status
///   of the shadow page are 0.
/// - The doublewords at [`SPE_START_ZEROED_COPY_OFFSETS`] of the shadow
///   page are 0.
///
/// While another request holds the physical SPU, the call also returns 0,
/// and the SPE stays on its run list. The doubleword at +184 is then
/// [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`], and the status doubleword of the
/// shadow page is 2. The masks and the other words of the shadow page keep
/// their values.
///
/// r4 to r10 of the answer are 0 on each path.
///
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]: super::DESTRUCT_LOGICAL_SPE_BUSY_BIT
/// [`LOGICAL_SPE_TYPE_1_FLAGS`]: super::LOGICAL_SPE_TYPE_1_FLAGS
/// [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`]: super::LOGICAL_SPE_TYPE_1_STARTED_FLAGS
/// [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`]: super::LOGICAL_SPE_TYPE_1_RUNNING_FLAGS
/// [`LOGICAL_SPE_ENABLED_STATUS`]: super::LOGICAL_SPE_ENABLED_STATUS
///
/// Facts: `hcall:authenticate_program_segment`, `topic:lv1.spe.start_method_of_a_type_1_spe`,
/// `lv1.spe.run_timeout_of_a_type_1_spe.9`, `lv1.spe.execution_status_of_an_spe.2`.
pub const AUTHENTICATE_PROGRAM_SEGMENT_HANDLERS: &[AuthenticateProgramSegmentHandler] =
    &[AuthenticateProgramSegmentHandler {
        firmware: "4.93",
        handler: 0x31C468,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn authenticate_program_segment_handler(
    firmware: &str,
) -> Option<&'static AuthenticateProgramSegmentHandler> {
    AUTHENTICATE_PROGRAM_SEGMENT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `authenticate_program_segment` for an r3 that names no SPE or
/// an SPE of a type other than 1: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x31C344-0x31C360] [OFW-4.93 lv1 a:0x31C3F8-0x31C408].
pub const AUTHENTICATE_PROGRAM_SEGMENT_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `authenticate_program_segment` for a type 1 SPE whose earlier
/// request waits on a run list or holds the physical SPU:
/// `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x3156CC-0x315700] [OFW-4.93 lv1 a:0x315738-0x31575C].
pub const AUTHENTICATE_PROGRAM_SEGMENT_WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

/// The r3 of `logical_spu_set_run_timeout` for a type 1 SPE whose
/// doubleword at +184 is not
/// [`LOGICAL_SPE_TYPE_1_FLAGS`](super::LOGICAL_SPE_TYPE_1_FLAGS):
/// `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x31568C-0x3156AC]. An SPE whose request waits on a run
/// list or holds the physical SPU has another value there.
pub const SPE_RUN_TIMEOUT_WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

/// The transition events that the start of a type 1 SPE sends to the SPE's
/// transition notifier: 2 [OFW-4.93 lv1 a:0x3157BC-0x3157C4] and 4
/// [OFW-4.93 lv1 a:0x316698-0x3166A0]. When the physical SPU does not
/// start, lv1 sends 1 in place of 4 [OFW-4.93 lv1 a:0x3167D4-0x3167F0], and
/// r3 of the call is still 0.
///
/// lv1 sends an event only when the notifier's mask shares a bit with it
/// [OFW-4.93 lv1 a:0x2F9988-0x2F9998]. The kernel's mask is 1
/// [OFW-4.93 lv2_kernel a:0x800000000004F228-0x800000000004F238].
pub const SPE_START_EVENTS: u64 = 0b110;

/// The interrupt mask that the start of a type 1 SPE gives each interrupt
/// class, in place of the mask of `set_spe_interrupt_mask`
/// [OFW-4.93 lv1 a:0x31978C-0x3197A4] [OFW-4.93 lv1 a:0x329AE0-0x329AF4].
pub const SPE_START_INTERRUPT_MASKS: [u64; SPE_IRQ_CLASSES] = [0, 3, 3];

/// The offset in an SPE's shadow page of each copy of an interrupt status,
/// fault or error register of the physical SPU, a doubleword each.
///
/// One lv1 function stores 0 in each copy, in this order
/// [OFW-4.93 lv1 a:0x2FC138-0x2FC17C]. These operations run it:
/// - The start of a type 1 or type 2 SPE runs it before it stores 0 in the
///   completion words [OFW-4.93 lv1 a:0x319C0C].
/// - The enable of a type 0 SPE runs it before it stores
///   [`LOGICAL_SPE_ENABLED_STATUS`](super::LOGICAL_SPE_ENABLED_STATUS)
///   [OFW-4.93 lv1 a:0x2FBC14-0x2FBC18] [OFW-4.93 lv1 a:0x2FC314].
///
/// Facts: `lv1.spe.set_slb_type_2_start_call`.
pub const SPE_START_ZEROED_COPY_OFFSETS: [u64; 8] =
    [0x610, 0x620, 0x800, 0x810, 0xC00, 0x140, 0x148, 0x150];

/// The offset in a type 1 SPE's shadow page of its completion code, a
/// doubleword. The start of the SPE stores 0 in it
/// [OFW-4.93 lv1 a:0x319C58-0x319C5C].
pub const SPE_COMPLETION_CODE_OFFSET: u64 = 0xF10;

/// The offset in a type 1 SPE's shadow page of its completion error, a
/// word. The start of the SPE stores 0 in it
/// [OFW-4.93 lv1 a:0x319C60-0x319C64].
pub const SPE_COMPLETION_ERROR_OFFSET: u64 = 0xF18;

/// The offset in a type 1 SPE's shadow page of its completion status, a
/// word. The start of the SPE stores 0 in it
/// [OFW-4.93 lv1 a:0x319C60-0x319C68].
///
/// The end of a request copies the `SPU_Status` word of the physical SPU
/// to it [OFW-4.93 lv1 a:0x319CDC-0x319CF0].
pub const SPE_COMPLETION_STATUS_OFFSET: u64 = 0x30;
