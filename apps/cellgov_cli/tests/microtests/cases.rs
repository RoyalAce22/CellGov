//! The bootable microtests' expectation table: one entry per microtest,
//! one expectation per `u32` of its CGOV payload, each derived from the
//! test's documented output layout. Shared by the boot suite and the
//! hardware-capture checks.

use cellgov_ps3_abi::hw::rsx::{
    CELL_GCM_DISPLAY_FLIP_STATUS_DONE, CELL_GCM_DISPLAY_FLIP_STATUS_WAITING,
};
use cellgov_ps3_abi::hw::spu::{
    event, MFC_ATOMIC_STAT_G, MFC_ATOMIC_STAT_S, MFC_ATOMIC_STAT_U, SPU_IN_MBOX_DEPTH,
    SPU_OUT_INTR_MBOX_DEPTH, SPU_STATUS_P, SPU_STATUS_R, SPU_STATUS_W,
};
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::spu::{
    event as group_event, group_join_cause, raw_spu, IMAGE_PATH_MAX, IMAGE_PATH_NAME_MAX,
};

/// What a payload word must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// Fixed by the test's design (a derived sum, a sentinel, a count).
    Exact(u32),
    /// Must have happened at least once, but the count is not fixed.
    NonZero,
    /// Varies with scheduler interleaving; asserting it would pin the
    /// scheduler rather than the behaviour under test.
    Any,
}

pub struct Case {
    pub name: &'static str,
    /// Scheduler-step cap. Generous: the outcome assertion catches a
    /// wedge, so a tight cap would only convert a real hang into a
    /// confusing `Timeout`.
    pub max_steps: usize,
    /// One entry per `u32` in the CGOV payload, in wire order. The
    /// length also pins the payload size, so a struct that grows or
    /// shrinks a field fails here rather than being silently ignored.
    pub fields: &'static [(&'static str, Expect)],
}

pub use Expect::{Any, Exact, NonZero};

/// `MESSAGES` for both producer-consumer tests; the reported sum is
/// the triangular number `N*(N-1)/2`.
const PRODCONS_MESSAGES: u32 = 32;
const PRODCONS_SUM: u32 = PRODCONS_MESSAGES * (PRODCONS_MESSAGES - 1) / 2;

/// `MESSAGES` for the event-queue test.
const PUBSUB_MESSAGES: u32 = 16;
const PUBSUB_SUM: u32 = PUBSUB_MESSAGES * (PUBSUB_MESSAGES - 1) / 2;

/// `INCREMENTS_PER_THREAD` for the two PPU counter tests; two threads
/// each do this many, so a counter short of `2 * N` means a lost
/// update.
const PPU_INCREMENTS: u32 = 64;

/// `INCREMENTS_PER_THREAD` for the two-SPU atomic test.
const SPU_INCREMENTS: u32 = 32;

/// `SIGNAL_WORD` the SPU thread window test's sender signals.
const SPU_ALIAS_SIGNAL_WORD: u32 = 0xC0DE_0001;

/// spu_intr_mbox_to_event_queue's payload, in order:
/// - the setup;
/// - the SPU's answers and mailbox counts;
/// - queue 1's two events and its empty receive;
/// - queue 2's event and its empty receive.
const INTR_MBOX_EVENT_FIELDS: [(&str, Expect); 36] = intr_mbox_event_fields();

const fn intr_mbox_event_fields() -> [(&'static str, Expect); 36] {
    const SOURCE_HIGH: u32 = (group_event::THREAD_USER_KEY >> 32) as u32;
    const SOURCE_LOW: u32 = group_event::THREAD_USER_KEY as u32;
    /// spu/main.c's CONNECTED_PORT.
    const CONNECTED_PORT: u32 = 3;
    /// ppu/main.c's GROUP_PORT_ASKED.
    const GROUP_PORT: u32 = 10;
    [
        ("step", Exact(0)),
        ("rc", Exact(0)),
        ("group_port", Exact(GROUP_PORT)),
        ("setup_pad", Exact(0)),
        // LV2 empties the interrupt mailbox it reads.
        ("intr_count_before", Exact(SPU_OUT_INTR_MBOX_DEPTH)),
        ("send_answer", Exact(0)),
        ("send_full_answer", Exact(errno::CELL_EBUSY.code)),
        ("send_unconnected_answer", Exact(errno::CELL_ENOTCONN.code)),
        ("send_group_port_answer", Exact(0)),
        // Neither throw left an answer in the inbound mailbox.
        ("in_count_after", Exact(0)),
        ("intr_count_after", Exact(SPU_OUT_INTR_MBOX_DEPTH)),
        ("spu_pad", Exact(0)),
        // The send: data2 holds the port and the word's data0, and data3
        // holds the `SPU_WrOutMbox` word.
        ("first_receive", Exact(0)),
        ("first_source_high", Exact(SOURCE_HIGH)),
        ("first_source_low", Exact(SOURCE_LOW)),
        ("first_data1_is_thread", Exact(1)),
        ("first_port", Exact(CONNECTED_PORT)),
        ("first_data0", Exact(0x12_3456)),
        ("first_data3_high", Exact(0)),
        ("first_data3", Exact(0xCAFE_BABE)),
        // The throw that filled the queue.
        ("second_receive", Exact(0)),
        ("second_source_high", Exact(SOURCE_HIGH)),
        ("second_source_low", Exact(SOURCE_LOW)),
        ("second_data1_is_thread", Exact(1)),
        ("second_port", Exact(CONNECTED_PORT)),
        ("second_data0", Exact(0x65_4321)),
        ("second_data3_high", Exact(0)),
        ("second_data3", Exact(0xDEAD_BEEF)),
        // The send and the throw to the full queue left no event.
        ("third_receive", Exact(errno::CELL_ETIMEDOUT.code)),
        ("group_receive", Exact(0)),
        ("group_data1_is_thread", Exact(1)),
        ("group_port_word", Exact(GROUP_PORT)),
        ("group_data0", Exact(0x99_9999)),
        ("group_data3", Exact(0xAAAA_AAAA)),
        ("group_second_receive", Exact(errno::CELL_ETIMEDOUT.code)),
        ("pad", Exact(0)),
    ]
}

/// spu_thread_window_slots's payload, in order:
/// - the failed step and its code;
/// - the join cause and status of its three groups;
/// - what slot 0 got through each slot's local-store alias;
/// - each slot's signal record;
/// - the yield marker.
const WINDOW_SLOTS_FIELDS: [(&str, Expect); 44] = window_slots_fields();

const fn window_slots_fields() -> [(&'static str, Expect); 44] {
    let mut fields = [("pad", Exact(0)); 44];
    fields[0] = ("step", Exact(0));
    fields[1] = ("rc", Exact(0));
    fields[2] = ("window_cause", Exact(group_join_cause::ALL_THREADS_EXIT));
    fields[3] = ("window_status", Exact(0));
    fields[4] = ("group_exit_cause", Exact(group_join_cause::GROUP_EXIT));
    // spu/main.c's GROUP_EXIT_STATUS.
    fields[5] = ("group_exit_status", Exact(0x1234));
    fields[6] = ("yield_cause", Exact(group_join_cause::ALL_THREADS_EXIT));
    fields[7] = ("yield_status", Exact(0));
    let mut slot = 0;
    while slot < 4 {
        let mut word = 0;
        while word < 4 {
            let pattern = 0x5A00_0000 | (slot as u32) << 16 | word as u32;
            fields[8 + slot * 4 + word] = ("window", Exact(pattern));
            word += 1;
        }
        // Slot 0 collects one bit from each other slot; slot n gets
        // the release word 0xB0 + n.
        let signal = if slot == 0 { 0xE } else { 0xB0 + slot as u32 };
        fields[24 + slot * 4] = ("slot", Exact(slot as u32));
        fields[25 + slot * 4] = ("signal", Exact(signal));
        slot += 1;
    }
    fields[40] = ("yield_marker", Exact(0x5949_4C44));
    fields
}

/// spu_image_segments's payload, in order:
/// - the failed step and its code;
/// - the four initialize answers;
/// - the sixteen open answers;
/// - the local store at the COPY range, at the two FILL ranges, and at
///   a range in no segment.
const IMAGE_SEGMENTS_FIELDS: [(&str, Expect); 40] = image_segments_fields();

/// The probe's open cases: short names or one long name, and the path
/// length without its NUL.
const IMAGE_OPEN_CASES: [(bool, usize); 16] = [
    (false, 255),
    (false, 256),
    (false, 269),
    (false, 270),
    (false, 271),
    (false, 1022),
    (false, 1023),
    (false, 1024),
    (false, 1025),
    (false, 2048),
    (true, 1022),
    (true, 1023),
    (true, 1024),
    (true, 1025),
    (true, 2048),
    (false, 0),
];

/// What `sys_spu_image_open` answers for a path of `length` bytes under
/// `/dev_hdd0/tmp/` that names no file.
const fn image_open_answer(short_names: bool, length: usize) -> u32 {
    const PREFIX: usize = "/dev_hdd0/tmp/".len();
    let longest = if short_names || length <= PREFIX {
        1
    } else {
        length - PREFIX
    };
    if length < IMAGE_PATH_MAX && longest > IMAGE_PATH_NAME_MAX {
        errno::CELL_ENAMETOOLONG.code
    } else {
        errno::CELL_ENOENT.code
    }
}

const fn image_segments_fields() -> [(&'static str, Expect); 40] {
    let mut fields = [("pad", Exact(0)); 40];
    fields[3] = ("type_3", Exact(errno::CELL_EINVAL.code));
    fields[4] = ("entry_3fffc", Exact(0));
    fields[5] = ("entry_40000", Exact(errno::CELL_EINVAL.code));
    let mut i = 0;
    while i < 16 {
        let (short_names, length) = IMAGE_OPEN_CASES[i];
        fields[8 + i] = ("open", Exact(image_open_answer(short_names, length)));
        i += 1;
    }
    // ppu/main.c's COPY_SOURCE; both FILL ranges read zero.
    let mut word = 0;
    while word < 4 {
        fields[24 + word] = ("copied", Exact(0xC0C0_C0C0 + 0x0101_0101 * word as u32));
        fields[28 + word] = ("filled", Exact(0));
        fields[32 + word] = ("filled_everywhere", Exact(0));
        fields[36 + word] = ("untouched", Exact(0));
        word += 1;
    }
    fields[0] = ("step", Exact(0));
    fields[1] = ("rc", Exact(0));
    fields[2] = ("initialize", Exact(0));
    fields
}

/// spu_raw_lifecycle's payload, in the order ppu/main.c lists. These
/// words take any value:
/// - a Raw SPU id: the console hands out the lowest id that no other
///   part of the system holds;
/// - an interrupt tag: its low bits count kernel objects;
/// - the status poll count: it follows the SPU's progress;
/// - an untouched PU interrupt mailbox register: it holds the physical
///   SPU's last word.
const RAW_LIFECYCLE_FIELDS: [(&str, Expect); 80] = raw_lifecycle_fields();

const fn raw_lifecycle_fields() -> [(&'static str, Expect); 80] {
    const EAGAIN: Expect = Exact(errno::CELL_EAGAIN.code);
    const EINVAL: Expect = Exact(errno::CELL_EINVAL.code);
    const ESRCH: Expect = Exact(errno::CELL_ESRCH.code);
    const EFAULT: Expect = Exact(errno::CELL_EFAULT.code);
    const EBUSY: Expect = Exact(errno::CELL_EBUSY.code);
    const OK: Expect = Exact(0);
    // spu/main.S reads 0x41 from the inbound mailbox, writes 0x42 to the
    // outbound one and 0x1EEF to the interrupt one, then stops with
    // 0x100 at local store 0x14.
    const STOPPED: u32 = 0x100 << 16 | SPU_STATUS_P;
    const STOP_NPC: u32 = 0x18;
    // SPU_Mbox_Stat: outbound count, free inbound entries << 8,
    // interrupt mailbox count << 16.
    const IN_FREE: u32 = SPU_IN_MBOX_DEPTH << 8;
    const INTR: u32 = 1 << 16;
    // Class 2 status bits B, S and M.
    const B: u32 = raw_spu::INT_STAT_MAILBOX_THRESHOLD as u32;
    const SM: u32 = (raw_spu::INT_STAT_STOP_AND_SIGNAL | raw_spu::INT_STAT_MAILBOX) as u32;
    [
        ("step", OK),
        ("rc", OK),
        ("create_before_initialize", EAGAIN),
        ("its_id", Exact(0xEEEE_EEEE)),
        ("initialize", OK),
        ("create_a", OK),
        ("id_a", Any),
        ("create_b", OK),
        ("id_b", Any),
        ("create_past_the_pool", EAGAIN),
        ("initialize_below_the_live_count", EBUSY),
        ("destroy_b", OK),
        ("destroy_b_again", ESRCH),
        ("destroy_no_such", ESRCH),
        ("create_null_id", EFAULT),
        ("tag_class_0", OK),
        ("tag_0", Any),
        ("tag_class_0_again", EAGAIN),
        ("tag_class_1", EINVAL),
        ("tag_class_2", OK),
        ("tag_2", Any),
        ("tag_no_such", ESRCH),
        ("set_mask_0", OK),
        ("get_mask_0", OK),
        ("mask_0", Exact(0x7)),
        ("set_mask_2", OK),
        ("mask_2", Exact(0xF)),
        ("set_mask_class_1", EINVAL),
        ("set_mask_no_such", ESRCH),
        ("get_stat_0", OK),
        ("stat_0", OK),
        ("set_cfg_3", OK),
        ("get_cfg", OK),
        ("cfg_3", Exact(3)),
        ("set_cfg_4", OK),
        ("cfg_4", Exact(4 & raw_spu::CFG_MASK)),
        ("recover", EINVAL),
        ("recover_no_such", ESRCH),
        ("status_before", Exact(0)),
        ("mbox_stat_before", Exact(IN_FREE)),
        ("local_store_word", Exact(0xCAFE_F00D)),
        ("mbox_stat_after_in", Exact(IN_FREE - (1 << 8))),
        ("polls", Any),
        ("status_stopped", Exact(STOPPED)),
        ("npc", Exact(STOP_NPC)),
        ("mbox_stat_stopped", Exact(INTR | IN_FREE | 1)),
        ("out_mbox", Exact(0x42)),
        ("mbox_stat_after_out", Exact(INTR | IN_FREE)),
        ("get_stat_2", OK),
        ("stat_2", Exact(B | SM)),
        ("read_puint_mb", OK),
        ("puint_mb", Exact(0x1EEF)),
        ("mbox_stat_after_puint", Exact(IN_FREE)),
        ("stat_2_after_puint", Exact(B | SM)),
        ("clear_stat_2", OK),
        ("stat_2_cleared", Exact(B)),
        ("destroy_a", OK),
        ("read_puint_mb_untouched", OK),
        ("puint_mb_untouched", Any),
        ("read_puint_mb_again", OK),
        ("puint_mb_again", Exact(0x1EEF)),
        ("create_null_id_pool_full", EAGAIN),
        ("create_after_null_id", OK),
        ("its_id", Any),
        ("set_mask_no_such_class_1", EINVAL),
        ("get_mask_no_such_class_1", EINVAL),
        ("tag_no_such_class_1", EINVAL),
        ("get_mask_null", EFAULT),
        ("create_unmapped_id", EFAULT),
        ("create_after_unmapped_id", OK),
        ("its_id", Any),
        ("read_puint_mb_unmapped", EFAULT),
        ("get_cfg_null", EFAULT),
        ("set_mask_class_3", EINVAL),
        ("tag_null", EFAULT),
        ("tag_after_null", OK),
        ("get_stat_2_c", OK),
        ("stat_2_c", Exact(B)),
        ("pad", Exact(0)),
        ("pad", Exact(0)),
    ]
}

/// spu_raw_window_modes's payload, in the order ppu/main.c lists. These
/// words take any value:
/// - the Raw SPU id: the console hands out the lowest id that no other
///   part of the system holds;
/// - the two poll counts: they follow the SPU's progress.
const RAW_WINDOW_MODES_FIELDS: [(&str, Expect); 32] = raw_window_modes_fields();

const fn raw_window_modes_fields() -> [(&'static str, Expect); 32] {
    const OK: Expect = Exact(0);
    // spu/main.S starts at local store 0x80, writes 0x11 and 0x22 to the
    // interrupt mailbox, and stops with 0x101 at 0xA4.
    const STOPPED: u32 = 0x101 << 16 | SPU_STATUS_P;
    const STOP_NPC: u32 = 0xA8;
    const IN_FREE: u32 = SPU_IN_MBOX_DEPTH << 8;
    const INTR: u32 = 1 << 16;
    const B: u32 = raw_spu::INT_STAT_MAILBOX_THRESHOLD as u32;
    const SM: u32 = (raw_spu::INT_STAT_STOP_AND_SIGNAL | raw_spu::INT_STAT_MAILBOX) as u32;
    let mut fields = [("pad", OK); 32];
    fields[0] = ("step", OK);
    fields[1] = ("rc", OK);
    fields[2] = ("initialize", OK);
    fields[3] = ("create", OK);
    fields[4] = ("id", Any);
    fields[5] = ("set_cfg_1", OK);
    fields[6] = ("get_cfg", OK);
    fields[7] = ("cfg", Exact(1));
    fields[8] = ("mbox_stat_first_message", Exact(INTR | IN_FREE));
    fields[9] = ("polls_first_message", Any);
    fields[10] = ("status_second_waits", Exact(SPU_STATUS_R | SPU_STATUS_W));
    fields[11] = ("read_puint_mb", OK);
    fields[12] = ("puint_mb", Exact(0x11));
    fields[13] = ("status_stopped", Exact(STOPPED));
    fields[14] = ("polls_stopped", Any);
    fields[15] = ("npc", Exact(STOP_NPC));
    fields[16] = ("mbox_stat_stopped", Exact(INTR | IN_FREE));
    fields[17] = ("get_stat_2", OK);
    fields[18] = ("stat_2", Exact(B | SM));
    fields[19] = ("read_puint_mb_second", OK);
    fields[20] = ("puint_mb_second", Exact(0x22));
    // SPU_Cfg 1: register 1 ORs 0x1 and 0x2; register 2 keeps the last
    // of 0x10 and 0x20.
    fields[21] = ("signal_1_or", Exact(0x3));
    fields[22] = ("signal_2_overwrite", Exact(0x20));
    fields[23] = ("destroy", OK);
    fields
}

/// The flip status once a flip lands.
const FLIP_STATUS_DONE: u32 = CELL_GCM_DISPLAY_FLIP_STATUS_DONE as u32;

/// The flip status a reset leaves.
const FLIP_STATUS_WAITING: u32 = CELL_GCM_DISPLAY_FLIP_STATUS_WAITING as u32;

/// `sys_ppu_thread_exit` value both thread microtests hand to `join`.
const THREAD_EXIT_RETVAL: u32 = 0xCAFE_F00D;

/// `LINE_LEN` of lv2_tty_write_line: the byte length of the line its
/// `ppu/main.c` writes.
const TTY_LINE_LEN: u32 = 22;

/// The sentinel lv2_tty_write_line stores in both words of its count
/// doubleword before `sys_tty_write`.
const TTY_COUNT_SENTINEL: u32 = 0xFFFF_FFFF;

/// Expands each named big-endian 64-bit payload slot into the `u32`
/// fields of its high half and its low half.
macro_rules! u64_slots {
    ($($name:literal => $value:expr),* $(,)?) => {
        &[$(
            (concat!($name, "_hi"), Exact((($value as u64) >> 32) as u32)),
            (concat!($name, "_lo"), Exact(($value as u64) as u32)),
        )*]
    };
}

/// An LV2 error code as the event flag microtests store it: the
/// syscall's 32-bit answer, sign-extended to a 64-bit slot.
const fn slot_rc(err: errno::Lv2ErrCode) -> u64 {
    err.code as i32 as i64 as u64
}

const EF_ESRCH: u64 = slot_rc(errno::CELL_ESRCH);
const EF_EINVAL: u64 = slot_rc(errno::CELL_EINVAL);
const EF_EFAULT: u64 = slot_rc(errno::CELL_EFAULT);
const EF_EBUSY: u64 = slot_rc(errno::CELL_EBUSY);
const EF_ECANCELED: u64 = slot_rc(errno::CELL_ECANCELED);
/// The sentinel the event flag microtests store in a 32-bit id or
/// count word before the call.
const EF_WORD_SENTINEL: u64 = 0xA5A5_A5A5;
/// The text "NOTNEEDE": the slot of a call the run did not need to
/// make.
const EF_NOT_NEEDED: u64 = 0x4E4F_544E_4545_4445;

/// lv2_event_flag_answers's initial value for its long-lived flag.
const EF_WIDE: u64 = 0x8000_0001_0000_0001;
/// lv2_event_flag_answers's initial value for its clearing-trywait flag.
const EF_TRY_INIT: u64 = 0x8000_0003_0000_0005;
/// The bits lv2_event_flag_answers's clearing trywait asks for.
const EF_TRY_BITS: u64 = 0x0000_0002_0000_0004;
/// lv2_event_flag_answers's initial value for its set flag.
const EF_SET_INIT: u64 = 0x0000_0001_0000_0010;
const EF_SET_1: u64 = EF_SET_INIT | 0x8000_0000_0000_0001;
const EF_SET_2: u64 = EF_SET_1 | 0x0000_0000_F000_0000;
const EF_SET_3: u64 = EF_SET_2 | 0x0000_0002_0000_0020;
/// The console's clear keeps the bits of its pattern and removes the
/// others.
const EF_CLEAR_WIDE: u64 = 0xF0F0_F0F0_0F0F_0F0F & 0xFFFF_0000_FFFF_0000;
const EF_CLEAR_INIT: u64 = 0x00FF_00FF_00FF_00FF;

/// The three bits lv2_event_flag_wake_order's AND waiter asks for.
const EF_AND_BITS: u64 = 0x8000_0001_0000_0004;
/// The bit outside the collector's pattern in lv2_event_flag_wake_order.
const EF_KEEP: u64 = 0x4000_0000_0000_0000;
/// The single bit the wake-order waiters of lv2_event_flag_wake_order
/// wait for.
const EF_ORDER_BIT: u64 = 0x8;

/// lv2_process_object_counts's call slots, kernel-object output slots,
/// snapshots and class ids per snapshot (its `ppu/layout.h`).
const PO_RCS: usize = 29;
const PO_IDS: usize = 14;
const PO_SNAPS: usize = 28;
const PO_CLASSES: usize = 24;
/// Bytes of its PARAM.SFO buffer, and the bytes call 30 writes there.
const PO_PSFO_BYTES: usize = 256;
const PO_PSFO_WRITTEN: usize = 64;
/// A word of a kernel output the kernel did not write: every byte is
/// preset to 0xA5.
const PO_OUT_SENTINEL: u32 = 0xA5A5_A5A5;
/// The slot value of a call or snapshot a class did not need.
const PO_SKIP: u32 = 0x5C1F_5C1F;
/// Payload words: eight header slots, the call and output slots, the two
/// call-30 answers, the buffer and the snapshots, at two words a slot.
const PO_WORDS: usize =
    2 * (8 + PO_RCS + PO_IDS + 2) + PO_PSFO_BYTES / 4 + 2 * 2 * PO_SNAPS * PO_CLASSES;

/// Class indexes, in the probe's class-id order 0x08 0x0A 0x0B 0x0E 0x11
/// 0x21 0x22 0x23 0x24 0x41 0x42 0x43 0x44 0x45 0x65 0x73 0x85 0x86 0x88
/// 0x8D 0x95 0x96 0x97 0x98.
const PO_PORT: usize = 3;
const PO_TIMER: usize = 4;
const PO_PRX: usize = 7;
const PO_FD: usize = 15;
const PO_MUTEX: usize = 16;
const PO_COND: usize = 17;
const PO_RWLOCK: usize = 18;
const PO_QUEUE: usize = 19;
const PO_LWMUTEX: usize = 20;
const PO_SEM: usize = 21;
const PO_LWCOND: usize = 22;
const PO_FLAG: usize = 23;

/// The counts a game process holds before it creates anything: the
/// objects of the system modules the console loads into every process.
/// The reference console's capture shows them.
const PO_BASELINE: [u32; PO_CLASSES] = {
    let mut counts = [0; PO_CLASSES];
    counts[PO_PRX] = 8;
    counts[PO_MUTEX] = 7;
    counts[PO_COND] = 10;
    counts[PO_QUEUE] = 1;
    counts[PO_LWMUTEX] = 11;
    counts
};

/// What each snapshot after the first changes: the class and the step,
/// in snapshot order. The descriptor close (snapshot 14) changes nothing:
/// the console's close leaves the descriptor counted. Snapshot 24 follows
/// an lwmutex and lwcond create and the lwmutex destroy, which the console
/// accepts with the lwcond alive, so only the lwcond is left counted.
const PO_STEPS: [(usize, i32); PO_SNAPS - 1] = [
    (PO_TIMER, 1),
    (PO_FD, 1),
    (PO_PORT, 1),
    (PO_RWLOCK, 1),
    (PO_COND, 1), // and the cond's mutex: see po_counts
    (PO_LWMUTEX, 1),
    (PO_LWCOND, 1),
    (PO_LWCOND, -1),
    (PO_LWMUTEX, -1),
    (PO_COND, -1),
    (PO_MUTEX, -1),
    (PO_RWLOCK, -1),
    (PO_PORT, -1),
    (PO_FD, 0),
    (PO_TIMER, -1),
    (PO_MUTEX, 1),
    (PO_MUTEX, -1),
    (PO_SEM, 1),
    (PO_SEM, -1),
    (PO_FLAG, 1),
    (PO_FLAG, -1),
    (PO_QUEUE, 1),
    (PO_QUEUE, -1),
    (PO_LWCOND, 1),
    (PO_LWCOND, -1),
    // Snapshots 26 and 27 change nothing: 26 is the skipped retry of the
    // lwmutex destroy, and 27 is the final one.
    (PO_FD, 0),
    (PO_FD, 0),
];

/// The snapshot whose slots all hold [`PO_SKIP`]: the second lwmutex
/// destroy of the destroy-order case, which the run does not need.
const PO_SKIPPED_SNAP: usize = 26;

const fn po_counts(snap: usize) -> [u32; PO_CLASSES] {
    let mut counts = PO_BASELINE;
    let mut s = 1;
    while s <= snap {
        let (class, step) = PO_STEPS[s - 1];
        counts[class] = (counts[class] as i32 + step) as u32;
        // The mutex the cond needs is created just before snapshot 5.
        if s == 5 {
            counts[PO_MUTEX] += 1;
        }
        s += 1;
    }
    counts
}

/// The bytes call 30 writes for the runner's title: 0x01, the title id
/// "CGOV00001", then zeros. The reference console's capture shows them.
const PO_PSFO: [u8; PO_PSFO_WRITTEN] = {
    let mut bytes = [0; PO_PSFO_WRITTEN];
    let id = *b"CGOV00001";
    bytes[0] = 0x01;
    let mut i = 0;
    while i < id.len() {
        bytes[1 + i] = id[i];
        i += 1;
    }
    bytes
};

/// lv2_process_object_counts's payload, in order:
/// - the failure record, the sentinel count and the five layout counts;
/// - each call's return code;
/// - the kernel-assigned ids, which vary from run to run;
/// - the two call-30 answers and the buffer;
/// - each snapshot: per class, the answer and the count. The count is a
///   32-bit word in the high half of its slot, and the low half keeps
///   the sentinel.
static PROCESS_OBJECT_COUNTS_FIELDS: [(&str, Expect); PO_WORDS] = process_object_counts_fields();

const fn process_object_counts_fields() -> [(&'static str, Expect); PO_WORDS] {
    let mut fields = [("pad", Exact(0)); PO_WORDS];
    let header: [(&str, u32); 8] = [
        ("step", 0),
        ("rc", 0),
        ("unfilled", 0),
        ("snapshots", PO_SNAPS as u32),
        ("classes", PO_CLASSES as u32),
        ("calls", PO_RCS as u32),
        ("ids", PO_IDS as u32),
        ("psfo_bytes", PO_PSFO_BYTES as u32),
    ];
    let mut w = 0;
    let mut i = 0;
    while i < header.len() {
        fields[w] = (header[i].0, Exact(0));
        fields[w + 1] = (header[i].0, Exact(header[i].1));
        w += 2;
        i += 1;
    }
    i = 0;
    while i < PO_RCS {
        // Every create, destroy and close answers 0; the last call slot
        // is the retry the run does not need.
        let rc = if i == PO_RCS - 1 { PO_SKIP } else { 0 };
        fields[w] = ("call_rc", Exact(0));
        fields[w + 1] = ("call_rc", Exact(rc));
        w += 2;
        i += 1;
    }
    i = 0;
    while i < 2 * PO_IDS {
        fields[w] = ("id", Any);
        w += 1;
        i += 1;
    }
    let efault = slot_rc(errno::CELL_EFAULT);
    fields[w] = ("psfo_rc", Exact(0));
    fields[w + 1] = ("psfo_rc", Exact(0));
    fields[w + 2] = ("psfo_null_rc", Exact((efault >> 32) as u32));
    fields[w + 3] = ("psfo_null_rc", Exact(efault as u32));
    w += 4;
    i = 0;
    while i < PO_PSFO_BYTES / 4 {
        let word = if i < PO_PSFO_WRITTEN / 4 {
            u32::from_be_bytes([
                PO_PSFO[4 * i],
                PO_PSFO[4 * i + 1],
                PO_PSFO[4 * i + 2],
                PO_PSFO[4 * i + 3],
            ])
        } else {
            PO_OUT_SENTINEL
        };
        fields[w] = ("psfo", Exact(word));
        w += 1;
        i += 1;
    }
    let mut snap = 0;
    while snap < PO_SNAPS {
        let counts = po_counts(snap);
        let mut class = 0;
        while class < PO_CLASSES {
            if snap == PO_SKIPPED_SNAP {
                fields[w] = ("snapshot_rc", Exact(0));
                fields[w + 1] = ("snapshot_rc", Exact(PO_SKIP));
                fields[w + 2] = ("snapshot_count", Exact(0));
                fields[w + 3] = ("snapshot_count", Exact(PO_SKIP));
            } else {
                fields[w] = ("snapshot_rc", Exact(0));
                fields[w + 1] = ("snapshot_rc", Exact(0));
                fields[w + 2] = ("snapshot_count", Exact(counts[class]));
                fields[w + 3] = ("snapshot_count", Exact(PO_OUT_SENTINEL));
            }
            w += 4;
            class += 1;
        }
        snap += 1;
    }
    fields
}

/// Payload words of lv2_paramsfo_fields: four header slots and the
/// 256-byte buffer, at two words a slot.
const PF_WORDS: usize = 2 * 4 + PO_PSFO_BYTES / 4;

/// lv2_paramsfo_fields's payload, in order of its manifest's layout
/// comment: the failure record, the call's answer, the buffer size and
/// the buffer. A title whose PARAM.SFO sets the fields other than
/// `TITLE_ID` gets the same record as one that sets none. The reference
/// console's capture shows it.
static PARAMSFO_FIELDS_FIELDS: [(&str, Expect); PF_WORDS] = paramsfo_fields_fields();

const fn paramsfo_fields_fields() -> [(&'static str, Expect); PF_WORDS] {
    let mut fields = [("psfo", Exact(PO_OUT_SENTINEL)); PF_WORDS];
    let header: [(&str, u32); 4] = [
        ("step", 0),
        ("rc", 0),
        ("psfo_rc", 0),
        ("psfo_bytes", PO_PSFO_BYTES as u32),
    ];
    let mut w = 0;
    let mut i = 0;
    while i < header.len() {
        fields[w] = (header[i].0, Exact(0));
        fields[w + 1] = (header[i].0, Exact(header[i].1));
        w += 2;
        i += 1;
    }
    i = 0;
    while i < PO_PSFO_WRITTEN / 4 {
        fields[w + i] = (
            "psfo",
            Exact(u32::from_be_bytes([
                PO_PSFO[4 * i],
                PO_PSFO[4 * i + 1],
                PO_PSFO[4 * i + 2],
                PO_PSFO[4 * i + 3],
            ])),
        );
        i += 1;
    }
    fields
}
const EF_CANCEL_INIT: u64 = 0x20;
/// The single bit lv2_event_flag_wake_order's two trywaiting threads
/// race for.
const EF_RACE_BIT: u64 = 0x40;

const SR_WORDS: usize = 154;
const SR_ESRCH: u32 = errno::CELL_ESRCH.code;
const SR_EINVAL: u32 = errno::CELL_EINVAL.code;
const SR_EBUSY: u32 = errno::CELL_EBUSY.code;
/// The text "NOTC": the slot of a call the run did not need to make.
const SR_NOT_CALLED: u32 = 0x4E4F_5443;
/// The text "PEND": a waiter's answer slot read while it was parked.
const SR_PARKED: u32 = 0x5045_4E44;
/// The preset of a kernel output word that the kernel did not write.
const SR_UNWRITTEN: u32 = 0xA5A5_A5A5;

/// lv2_semaphore_refusals_wakes's payload, in the order of its
/// manifest's layout comment. The reference console's capture shows:
/// - a create with a negative initial count and a positive maximum
///   succeeds;
/// - every call on id 0 or on a destroyed id answers ESRCH, a post of a
///   zero or negative count included;
/// - a post wakes parked waiters in park order, and each parked waiter
///   adds one to the room below the maximum: a post of 2 into a maximum
///   of 1 wakes two waiters, and a post of 4 into a maximum of 2 with
///   one waiter parked answers EBUSY and wakes nobody.
static SEMAPHORE_REFUSALS_WAKES_FIELDS: [(&str, Expect); SR_WORDS] = [
    ("failed_step", Exact(0)),
    ("failed_rc", Exact(0)),
    ("sentinel_count", Exact(0)),
    ("nslots", Exact(SR_WORDS as u32)),
    ("c1_create_rc", Exact(0)),
    ("c1_id_written", Exact(1)),
    ("c1_destroy_rc", Exact(0)),
    ("c2_create_rc", Exact(SR_EINVAL)),
    ("c2_id_written", Exact(0)),
    ("c2_destroy_rc", Exact(SR_NOT_CALLED)),
    ("c3_create_rc", Exact(SR_EINVAL)),
    ("c3_id_written", Exact(0)),
    ("c3_destroy_rc", Exact(SR_NOT_CALLED)),
    ("c4_create_rc", Exact(0)),
    ("c4_id_written", Exact(1)),
    ("c4_destroy_rc", Exact(0)),
    ("c5_create_rc", Exact(SR_EINVAL)),
    ("c5_id_written", Exact(0)),
    ("c5_destroy_rc", Exact(SR_NOT_CALLED)),
    ("stale_setup_create_rc", Exact(0)),
    ("stale_setup_destroy_rc", Exact(0)),
    ("zero_post1_rc", Exact(SR_ESRCH)),
    ("zero_post0_rc", Exact(SR_ESRCH)),
    ("zero_postneg_rc", Exact(SR_ESRCH)),
    ("zero_wait_timed_rc", Exact(SR_ESRCH)),
    ("zero_wait_untimed_rc", Exact(SR_ESRCH)),
    ("zero_get_value_rc", Exact(SR_ESRCH)),
    ("zero_get_value_word", Exact(SR_UNWRITTEN)),
    ("zero_trywait_rc", Exact(SR_ESRCH)),
    ("zero_destroy_rc", Exact(SR_ESRCH)),
    ("stale_post1_rc", Exact(SR_ESRCH)),
    ("stale_post0_rc", Exact(SR_ESRCH)),
    ("stale_postneg_rc", Exact(SR_ESRCH)),
    ("stale_wait_timed_rc", Exact(SR_ESRCH)),
    ("stale_wait_untimed_rc", Exact(SR_ESRCH)),
    ("stale_get_value_rc", Exact(SR_ESRCH)),
    ("stale_get_value_word", Exact(SR_UNWRITTEN)),
    ("stale_trywait_rc", Exact(SR_ESRCH)),
    ("stale_destroy2_rc", Exact(SR_ESRCH)),
    ("cnt_create_rc", Exact(0)),
    ("cnt_get_value0_rc", Exact(0)),
    ("cnt_get_value0_word", Exact(2)),
    ("cnt_wait_rc", Exact(0)),
    ("cnt_get_value1_rc", Exact(0)),
    ("cnt_get_value1_word", Exact(1)),
    ("cnt_trywait_rc", Exact(0)),
    ("cnt_get_value2_rc", Exact(0)),
    ("cnt_get_value2_word", Exact(0)),
    ("cnt_destroy_rc", Exact(0)),
    ("a_create_rc", Exact(0)),
    ("a_tcreate0_rc", Exact(0)),
    ("a_tcreate1_rc", Exact(0)),
    ("a_tcreate2_rc", Exact(0)),
    ("a_own0_flag", Exact(1)),
    ("a_own1_flag", Exact(1)),
    ("a_own2_flag", Exact(1)),
    ("a_own0_wait_rc", Exact(0)),
    ("a_own1_wait_rc", Exact(0)),
    ("a_own2_wait_rc", Exact(0)),
    ("c14_pre0_flag", Exact(0)),
    ("c14_pre1_flag", Exact(0)),
    ("c14_pre2_flag", Exact(0)),
    ("c14_post_rc", Exact(0)),
    ("c14_flag0", Exact(1)),
    ("c14_flag1", Exact(0)),
    ("c14_flag2", Exact(0)),
    ("c14_wait0_rc", Exact(0)),
    ("c14_wait1_rc", Exact(SR_PARKED)),
    ("c14_wait2_rc", Exact(SR_PARKED)),
    ("c14_get_value_rc", Exact(0)),
    ("c14_get_value_word", Exact(0)),
    ("c15_pre0_flag", Exact(1)),
    ("c15_pre1_flag", Exact(0)),
    ("c15_pre2_flag", Exact(0)),
    ("c15_post_rc", Exact(0)),
    ("c15_flag0", Exact(1)),
    ("c15_flag1", Exact(1)),
    ("c15_flag2", Exact(1)),
    ("c15_wait0_rc", Exact(0)),
    ("c15_wait1_rc", Exact(0)),
    ("c15_wait2_rc", Exact(0)),
    ("c15_get_value_rc", Exact(0)),
    ("c15_get_value_word", Exact(0)),
    ("a_release0_post_rc", Exact(SR_NOT_CALLED)),
    ("a_release1_post_rc", Exact(SR_NOT_CALLED)),
    ("a_release2_post_rc", Exact(SR_NOT_CALLED)),
    ("a_join0_rc", Exact(0)),
    ("a_join1_rc", Exact(0)),
    ("a_join2_rc", Exact(0)),
    ("a_destroy_rc", Exact(0)),
    ("c16_create_rc", Exact(0)),
    ("c16_tcreate_rc", Exact(0)),
    ("c16_own_flag", Exact(1)),
    ("c16_own_wait_rc", Exact(0)),
    ("c16_pre_flag", Exact(0)),
    ("c16_post_rc", Exact(0)),
    ("c16_flag", Exact(1)),
    ("c16_wait_rc", Exact(0)),
    ("c16_get_value_rc", Exact(0)),
    ("c16_get_value_word", Exact(1)),
    ("c16_release_post_rc", Exact(SR_NOT_CALLED)),
    ("c16_join_rc", Exact(0)),
    ("c16_destroy_rc", Exact(0)),
    ("c17_create_rc", Exact(0)),
    ("c17_tcreate_rc", Exact(0)),
    ("c17_own_flag", Exact(1)),
    ("c17_own_wait_rc", Exact(0)),
    ("c17_pre_flag", Exact(0)),
    ("c17_post_rc", Exact(SR_EBUSY)),
    ("c17_flag", Exact(0)),
    ("c17_wait_rc", Exact(SR_PARKED)),
    ("c17_get_value_rc", Exact(0)),
    ("c17_get_value_word", Exact(0)),
    ("c17_release_post_rc", Exact(0)),
    ("c17_release_flag", Exact(1)),
    ("c17_release_wait_rc", Exact(0)),
    ("c17_release_gv_rc", Exact(0)),
    ("c17_release_gv_word", Exact(0)),
    ("c17_join_rc", Exact(0)),
    ("c17_destroy_rc", Exact(0)),
    ("c18_create_rc", Exact(0)),
    ("c18_tcreate0_rc", Exact(0)),
    ("c18_tcreate1_rc", Exact(0)),
    ("c18_own0_flag", Exact(1)),
    ("c18_own1_flag", Exact(1)),
    ("c18_own0_wait_rc", Exact(0)),
    ("c18_own1_wait_rc", Exact(0)),
    ("c18_pre0_flag", Exact(0)),
    ("c18_pre1_flag", Exact(0)),
    ("c18_post_rc", Exact(0)),
    ("c18_flag0", Exact(1)),
    ("c18_flag1", Exact(1)),
    ("c18_wait0_rc", Exact(0)),
    ("c18_wait1_rc", Exact(0)),
    ("c18_get_value_rc", Exact(0)),
    ("c18_get_value_word", Exact(0)),
    ("c18_releaseA_post_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_flag0", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_flag1", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_wait0_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_wait1_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_gv_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseA_gv_word", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_post_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_flag0", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_flag1", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_wait0_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_wait1_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_gv_rc", Exact(SR_NOT_CALLED)),
    ("c18_releaseB_gv_word", Exact(SR_NOT_CALLED)),
    ("c18_join0_rc", Exact(0)),
    ("c18_join1_rc", Exact(0)),
    ("c18_destroy_rc", Exact(0)),
    ("extra_release_posts", Exact(0)),
];

pub const CASES: &[Case] = &[
    Case {
        name: "lv2_event_flag_answers",
        max_steps: 1_000_000,
        fields: u64_slots![
            "step" => 0,
            "rc" => 0,
            "unfilled" => 0,
            "create_null_id" => EF_EFAULT,
            "create_null_attr" => EF_EFAULT,
            "null_attr_id_word" => EF_WORD_SENTINEL,
            "null_attr_destroy" => EF_NOT_NEEDED,
            "create_zero_attr" => EF_EINVAL,
            "zero_attr_id_word" => EF_WORD_SENTINEL,
            "zero_attr_destroy" => EF_NOT_NEEDED,
            "create_wide" => 0,
            "wide_value" => EF_WIDE,
            "wide_get" => 0,
            "destroy_unknown" => EF_ESRCH,
            "destroy_zero" => EF_ESRCH,
            "create_b" => 0,
            "destroy_b" => 0,
            "destroy_b_again" => EF_ESRCH,
            // An AND wait for no bit is met at once and reports the value.
            "wait_and_zero" => 0,
            "wait_and_zero_result" => EF_WIDE,
            "wait_null_result" => 0,
            // Each refused wait and trywait stores 0 in its result word.
            "wait_all_mode" => EF_EINVAL,
            "wait_all_mode_result" => 0,
            "trywait_all_mode" => EF_EINVAL,
            "trywait_all_mode_result" => 0,
            "trywait_and_or_clear" => EF_EINVAL,
            "trywait_and_or_clear_result" => 0,
            "trywait_or_zero" => EF_EBUSY,
            "trywait_or_zero_result" => 0,
            "value_after_refusals" => EF_WIDE,
            "get_after_refusals" => 0,
            "create_d" => 0,
            "trywait_or_clear" => 0,
            "trywait_or_clear_result" => EF_TRY_INIT,
            "value_after_or_clear" => EF_TRY_INIT & !EF_TRY_BITS,
            "get_after_or_clear" => 0,
            "trywait_or_clear_again" => EF_EBUSY,
            "trywait_or_clear_again_result" => 0,
            "trywait_null_result" => 0,
            "value_after_null_result" => EF_TRY_INIT & !EF_TRY_BITS,
            "get_after_null_result" => 0,
            "set_zero_id" => EF_ESRCH,
            "create_e" => 0,
            "set_1" => 0,
            "value_after_set_1" => EF_SET_1,
            "get_after_set_1" => 0,
            "set_2" => 0,
            "value_after_set_2" => EF_SET_2,
            "get_after_set_2" => 0,
            "set_3" => 0,
            "value_after_set_3" => EF_SET_3,
            "get_after_set_3" => 0,
            "clear_zero_id" => EF_ESRCH,
            "clear_unknown" => EF_ESRCH,
            "create_f" => 0,
            "clear_wide" => 0,
            "value_after_clear_wide" => EF_CLEAR_WIDE,
            "get_after_clear_wide" => 0,
            "create_g" => 0,
            "clear_none" => 0,
            "value_after_clear_none" => 0,
            "get_after_clear_none" => 0,
            "create_h" => 0,
            "clear_all_ones" => 0,
            "value_after_clear_all_ones" => EF_CLEAR_INIT,
            "get_after_clear_all_ones" => 0,
            // Each refused cancel and get stores 0 in its output word.
            "cancel_zero_id" => EF_ESRCH,
            "cancel_zero_id_count" => 0,
            "cancel_unknown" => EF_ESRCH,
            "cancel_unknown_count" => 0,
            "cancel_no_waiter" => 0,
            "cancel_no_waiter_count" => 0,
            "value_after_cancel" => EF_WIDE,
            "get_after_cancel" => 0,
            "get_null_value" => EF_EFAULT,
            "get_zero_id" => EF_ESRCH,
            "get_zero_id_value" => 0,
            "destroy_a" => 0,
            "destroy_d" => 0,
            "destroy_e" => 0,
            "destroy_f" => 0,
            "destroy_g" => 0,
            "destroy_h" => 0,
        ],
    },
    Case {
        name: "lv2_event_flag_wake_order",
        max_steps: 1_000_000,
        fields: u64_slots![
            "step" => 0,
            "rc" => 0,
            "unfilled" => 0,
            // An AND waiter for three bits, one bit per set.
            "and_create" => 0,
            "and_start" => 0,
            "and_set_1" => 0,
            "and_done_after_1" => 0,
            "and_set_2" => 0,
            "and_done_after_2" => 0,
            "and_set_3" => 0,
            "and_done_after_3" => 1,
            "and_wait" => 0,
            "and_result" => EF_AND_BITS,
            "and_value" => EF_AND_BITS,
            "and_get" => 0,
            "and_join" => 0,
            "and_exit" => 0x29,
            "and_destroy" => 0,
            // Four chained workers finish in chain order, whatever their
            // priorities.
            "chain_create" => 0,
            "chain_start_0" => 0,
            "chain_start_1" => 0,
            "chain_start_2" => 0,
            "chain_start_3" => 0,
            "chain_go" => 0,
            "chain_wait_0" => 0,
            "chain_wait_1" => 0,
            "chain_wait_2" => 0,
            "chain_wait_3" => 0,
            "chain_result_0" => 0x1,
            "chain_result_1" => 0x3,
            "chain_result_2" => 0x7,
            "chain_result_3" => 0xF,
            "chain_seq_0" => 1,
            "chain_seq_1" => 2,
            "chain_seq_2" => 3,
            "chain_seq_3" => 4,
            "chain_set_0" => 0,
            "chain_set_1" => 0,
            "chain_set_2" => 0,
            "chain_set_3" => 0,
            "chain_join_0" => 0,
            "chain_join_1" => 0,
            "chain_join_2" => 0,
            "chain_join_3" => 0,
            "chain_exit_0" => 0x300,
            "chain_exit_1" => 0x301,
            "chain_exit_2" => 0x302,
            "chain_exit_3" => 0x303,
            "chain_value" => 0x1F,
            "chain_get" => 0,
            "chain_destroy" => 0,
            // A collector's OR waits with the clear rule: each result names
            // one worker's bit, and the bit outside the pattern stays.
            "collect_create" => 0,
            "collect_start" => 0,
            "collect_start_worker_0" => 0,
            "collect_start_worker_1" => 0,
            "collect_start_worker_2" => 0,
            "collect_set_0" => 0,
            "collect_set_1" => 0,
            "collect_set_2" => 0,
            "collect_wait_1" => 0,
            "collect_wait_2" => 0,
            "collect_wait_3" => 0,
            "collect_result_1" => EF_KEEP | 0x2,
            "collect_result_2" => EF_KEEP | 0x4,
            "collect_result_3" => EF_KEEP | 0x1_0000_0000,
            "collect_value_1" => EF_KEEP,
            "collect_value_2" => EF_KEEP,
            "collect_value_3" => EF_KEEP,
            "collect_get_1" => 0,
            "collect_get_2" => 0,
            "collect_get_3" => 0,
            "collect_join" => 0,
            "collect_exit" => 0x310,
            "collect_join_worker_0" => 0,
            "collect_join_worker_1" => 0,
            "collect_join_worker_2" => 0,
            "collect_exit_worker_0" => 0x320,
            "collect_exit_worker_1" => 0x321,
            "collect_exit_worker_2" => 0x322,
            "collect_destroy" => 0,
            // The priority protocol hands each set to the highest-priority
            // waiter: waiter 1 (998), then waiter 2 (1000), then waiter 0
            // (1002). The reached slots hold the waiter's index + 1.
            "prio_create" => 0,
            "prio_start_0" => 0,
            "prio_start_1" => 0,
            "prio_start_2" => 0,
            "prio_set_1" => 0,
            "prio_set_2" => 0,
            "prio_set_3" => 0,
            "prio_reached_1" => 2,
            "prio_reached_2" => 3,
            "prio_reached_3" => 1,
            "prio_wait_0" => 0,
            "prio_wait_1" => 0,
            "prio_wait_2" => 0,
            "prio_result_0" => EF_ORDER_BIT,
            "prio_result_1" => EF_ORDER_BIT,
            "prio_result_2" => EF_ORDER_BIT,
            "prio_value_1" => 0,
            "prio_value_2" => 0,
            "prio_value_3" => 0,
            "prio_get_1" => 0,
            "prio_get_2" => 0,
            "prio_get_3" => 0,
            "prio_join_0" => 0,
            "prio_join_1" => 0,
            "prio_join_2" => 0,
            "prio_exit_0" => 0x330,
            "prio_exit_1" => 0x331,
            "prio_exit_2" => 0x332,
            "prio_destroy" => 0,
            // The FIFO protocol hands each set to the waiters in park order.
            "fifo_create" => 0,
            "fifo_start_0" => 0,
            "fifo_start_1" => 0,
            "fifo_start_2" => 0,
            "fifo_set_1" => 0,
            "fifo_set_2" => 0,
            "fifo_set_3" => 0,
            "fifo_reached_1" => 1,
            "fifo_reached_2" => 2,
            "fifo_reached_3" => 3,
            "fifo_wait_0" => 0,
            "fifo_wait_1" => 0,
            "fifo_wait_2" => 0,
            "fifo_result_0" => EF_ORDER_BIT,
            "fifo_result_1" => EF_ORDER_BIT,
            "fifo_result_2" => EF_ORDER_BIT,
            "fifo_value_1" => 0,
            "fifo_value_2" => 0,
            "fifo_value_3" => 0,
            "fifo_get_1" => 0,
            "fifo_get_2" => 0,
            "fifo_get_3" => 0,
            "fifo_join_0" => 0,
            "fifo_join_1" => 0,
            "fifo_join_2" => 0,
            "fifo_exit_0" => 0x340,
            "fifo_exit_1" => 0x341,
            "fifo_exit_2" => 0x342,
            "fifo_destroy" => 0,
            // A cancel ends both parked waits with ECANCELED, stores the
            // flag value in each result word and leaves the value alone.
            "cancel_create" => 0,
            "cancel_start_0" => 0,
            "cancel_start_1" => 0,
            "cancel" => 0,
            "cancel_count" => 2,
            "cancel_value" => EF_CANCEL_INIT,
            "cancel_get" => 0,
            "cancel_wait_0" => EF_ECANCELED,
            "cancel_wait_1" => EF_ECANCELED,
            "cancel_result_0" => EF_CANCEL_INIT,
            "cancel_result_1" => EF_CANCEL_INIT,
            "cancel_reported_0" => 1,
            "cancel_reported_1" => 1,
            "cancel_rescue" => 0,
            "cancel_rescue_set" => EF_NOT_NEEDED,
            "cancel_destroy" => 0,
            // Two trywaits race for one bit: the higher-priority thread
            // takes it and the other is refused with result 0.
            "race_create" => 0,
            "race_start_0" => 0,
            "race_start_1" => 0,
            "race_set" => 0,
            "race_trywait_0" => 0,
            "race_trywait_1" => EF_EBUSY,
            "race_result_0" => EF_RACE_BIT,
            "race_result_1" => 0,
            "race_reported_0" => 1,
            "race_reported_1" => 1,
            "race_value" => 0,
            "race_get" => 0,
            "race_destroy" => 0,
        ],
    },
    Case {
        name: "lv2_paramsfo_fields",
        max_steps: 1_000_000,
        fields: &PARAMSFO_FIELDS_FIELDS,
    },
    Case {
        name: "lv2_process_object_counts",
        max_steps: 1_000_000,
        fields: &PROCESS_OBJECT_COUNTS_FIELDS,
    },
    Case {
        name: "lv2_semaphore_refusals_wakes",
        max_steps: 1_000_000,
        fields: &SEMAPHORE_REFUSALS_WAKES_FIELDS,
    },
    Case {
        name: "lv2_tty_write_line",
        max_steps: 1_000_000,
        fields: &[
            ("step", Exact(0)),
            ("rc", Exact(0)),
            ("tty_write_rc", Exact(0)),
            ("channel", Exact(0)),
            ("asked", Exact(TTY_LINE_LEN)),
            ("sentinel", Exact(TTY_COUNT_SENTINEL)),
            // sys_tty_write stores its count as a 32-bit word, so the
            // count fills the high word and the low word keeps the
            // sentinel. The reference console's capture shows this.
            ("count_high", Exact(TTY_LINE_LEN)),
            ("count_low", Exact(TTY_COUNT_SENTINEL)),
        ],
    },
    Case {
        name: "ppu_atomic_spinlock",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("counter", Exact(2 * PPU_INCREMENTS)),
            // Retry counts are 0 whenever the scheduler does not
            // interleave the two threads inside a lwarx/stwcx window.
            ("parent_retries", Any),
            ("child_retries", Any),
        ],
    },
    Case {
        name: "ppu_cond_prodcons",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("sum", Exact(PRODCONS_SUM)),
            ("producer_errs", Exact(0)),
            ("consumer_errs", Exact(0)),
        ],
    },
    Case {
        name: "ppu_lwcond_prodcons",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("sum", Exact(PRODCONS_SUM)),
            ("producer_errs", Exact(0)),
            ("consumer_errs", Exact(0)),
            ("create_unknown_lwmutex", Exact(errno::CELL_ESRCH.code)),
            ("signal_owned_no_waiter", Exact(errno::CELL_EPERM.code)),
            ("signal_not_owned_no_waiter", Exact(0)),
            ("signal_forced_no_waiter", Exact(errno::CELL_ENOENT.code)),
            ("destroy_unknown", Exact(errno::CELL_ESRCH.code)),
            ("signal_unknown_thread", Exact(errno::CELL_ESRCH.code)),
            ("signal_all_owned_no_waiter", Exact(0)),
            ("signal_all_not_owned_no_waiter", Exact(0)),
            ("timed_wait", Exact(errno::CELL_ETIMEDOUT.code)),
            ("lock_after_timeout", Exact(0)),
            ("destroy", Exact(0)),
            ("destroy_again", Exact(errno::CELL_ESRCH.code)),
        ],
    },
    Case {
        name: "ppu_event_flag_wakeall",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // Both waiters wake on the same set call and must observe
            // the same pattern, bits 0 and 1.
            ("waker_a", Exact(0b0011)),
            ("waker_b", Exact(0b0011)),
            ("wake_cnt", Exact(2)),
        ],
    },
    Case {
        name: "ppu_event_queue_pubsub",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("sum", Exact(PUBSUB_SUM)),
            ("errors", Exact(0)),
            ("last_data1", Exact(PUBSUB_MESSAGES - 1)),
        ],
    },
    Case {
        name: "ppu_lwmutex_counter",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("counter", Exact(2 * PPU_INCREMENTS)),
            ("lock_errors", Exact(0)),
            ("unlock_errors", Exact(0)),
        ],
    },
    Case {
        name: "ppu_semaphore_prodcons",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("sum", Exact(PRODCONS_SUM)),
            ("producer_errs", Exact(0)),
            ("consumer_errs", Exact(0)),
        ],
    },
    Case {
        name: "ppu_two_threads_disjoint_writes",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("child", Exact(0xAAAA_AAAA)),
            ("parent", Exact(0xBBBB_BBBB)),
            ("join_retval", Exact(THREAD_EXIT_RETVAL)),
        ],
    },
    Case {
        name: "process_spawn_wait",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("pid", Exact(0x0100_0600)),
            ("spawn_rc", Exact(0)),
            // The child's exit must be seen by polling, not instantly.
            ("polls", NonZero),
        ],
    },
    Case {
        name: "rsx_flip_status_transition",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // The reset leaves the status at WAITING until the flip lands.
            ("after_reset", Exact(FLIP_STATUS_WAITING)),
            ("done_iters", Any),
            ("last_status", Exact(FLIP_STATUS_DONE)),
        ],
    },
    Case {
        name: "rsx_label_write_poll",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("label_value", Exact(0xCAFE_BABE)),
            ("expected", Exact(0xCAFE_BABE)),
            ("spin_iters", Any),
        ],
    },
    Case {
        name: "rsx_semaphore_post",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // The report timer's low word moves with the clock. A timer
            // that stayed zero sets status bit 1, which `status` pins.
            ("timer_low", Any),
            ("spin_iters", Any),
            // The Z-pass pixel count, with nothing drawn.
            ("value", Exact(0)),
        ],
    },
    Case {
        name: "spu_atomic_cross_spu",
        max_steps: 1_000_000,
        fields: &[
            // Slot 0: SPU index 0's view.
            ("spu0_status", Exact(0)),
            ("spu0_counter_seen", Any),
            ("spu0_retries", Any),
            ("spu0_index", Exact(0)),
            // Slot 1: SPU index 1's view.
            ("spu1_status", Exact(0)),
            ("spu1_counter_seen", Any),
            ("spu1_retries", Any),
            ("spu1_index", Exact(1)),
            // Slot 2: the settled shared counter.
            ("final_pad0", Exact(0)),
            ("final_counter", Exact(2 * SPU_INCREMENTS)),
            ("final_pad2", Exact(0)),
            ("final_pad3", Exact(0)),
        ],
    },
    Case {
        name: "spu_ls_alias",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("signal_word", Exact(SPU_ALIAS_SIGNAL_WORD)),
            ("receiver_slot", Exact(1)),
            ("pad", Exact(0)),
            // The sender's buffer holds 0xA0 + i at byte i.
            ("received0", Exact(0xA0A1_A2A3)),
            ("received1", Exact(0xA4A5_A6A7)),
            ("received2", Exact(0xA8A9_AAAB)),
            ("received3", Exact(0xACAD_AEAF)),
        ],
    },
    Case {
        name: "spu_thread_window_slots",
        max_steps: 1_000_000,
        fields: &WINDOW_SLOTS_FIELDS,
    },
    Case {
        name: "spu_raw_lifecycle",
        max_steps: 1_000_000,
        fields: &RAW_LIFECYCLE_FIELDS,
    },
    Case {
        name: "spu_raw_window_modes",
        max_steps: 1_000_000,
        fields: &RAW_WINDOW_MODES_FIELDS,
    },
    Case {
        name: "spu_image_segments",
        max_steps: 1_000_000,
        fields: &IMAGE_SEGMENTS_FIELDS,
    },
    Case {
        name: "spu_lluc_publish",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            ("getllar_status", Exact(MFC_ATOMIC_STAT_G)),
            ("putllc_status", Exact(MFC_ATOMIC_STAT_S)),
            ("pad", Exact(0)),
            // The publisher's line holds PUBLISHED (0x77) at every byte.
            ("line0", Exact(0x7777_7777)),
            ("line1", Exact(0x7777_7777)),
            ("line2", Exact(0x7777_7777)),
            ("line3", Exact(0x7777_7777)),
            ("putlluc_status", Exact(MFC_ATOMIC_STAT_U)),
            ("publisher_pad0", Exact(0)),
            ("publisher_pad1", Exact(0)),
            ("publisher_pad2", Exact(0)),
        ],
    },
    Case {
        name: "spu_in_mbox_overrun",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // Five writes into four entries leave the mailbox full, and
            // the four reads empty it.
            ("count_before", Exact(4)),
            ("count_after", Exact(0)),
            ("pad", Exact(0)),
            // The fifth write (0x55) overwrote the newest entry (0x44).
            ("message0", Exact(0x11)),
            ("message1", Exact(0x22)),
            ("message2", Exact(0x33)),
            ("message3", Exact(0x55)),
        ],
    },
    Case {
        name: "spu_interrupt_mbox",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // The handler took the PPU's message.
            ("message", Exact(0xC0DE)),
            ("handler_event_status", Exact(event::MB)),
            // An interrupt turns interrupts off; irete turns them on.
            ("handler_mach_stat", Exact(0)),
            ("mach_stat_after", Exact(1)),
            ("in_mbox_count_after", Exact(0)),
            ("srr0_set", Exact(1)),
            ("pad", Exact(0)),
        ],
    },
    Case {
        name: "spu_intr_mbox_edges",
        max_steps: 1_000_000,
        fields: &[
            ("step", Exact(0)),
            ("rc", Exact(0)),
            // A queue connected to an SPU port destroys without the force
            // flag.
            ("destroy", Exact(0)),
            ("forced_destroy", Exact(0)),
            ("in_count_before", Exact(1)),
            // The waiting message reads first; the send's answer queues
            // behind it.
            ("first_read", Exact(0x5A5A_5A5A)),
            ("count_after_spin", Exact(1)),
            ("second_read", Exact(0)),
            ("destroyed_port_answer", Exact(errno::CELL_ENOTCONN.code)),
            ("in_count_after_throw", Exact(0)),
            ("intr_count", Exact(SPU_OUT_INTR_MBOX_DEPTH)),
            ("spu_pad", Exact(0)),
            // The send past the occupied mailbox delivered its event.
            ("receive", Exact(0)),
            ("data1_is_thread", Exact(1)),
            ("port", Exact(5)),
            ("data0", Exact(0x77_7777)),
            ("data3", Exact(0x8888_8888)),
            ("second_receive", Exact(errno::CELL_ETIMEDOUT.code)),
            ("pad0", Exact(0)),
            ("pad1", Exact(0)),
        ],
    },
    Case {
        name: "spu_intr_mbox_to_event_queue",
        max_steps: 1_000_000,
        fields: &INTR_MBOX_EVENT_FIELDS,
    },
    Case {
        name: "spu_mailbox_events",
        max_steps: 1_000_000,
        fields: &[
            ("step", Exact(0)),
            ("rc", Exact(0)),
            ("send_receive", Exact(0)),
            ("throw_receive", Exact(0)),
            ("start_mask", Exact(0)),
            // A thread starts with Le pending and Me clear. The count
            // under a Me-only mask is the Le count that the mask write
            // left behind.
            ("start_le_count", Exact(1)),
            ("start_me_count", Exact(1)),
            ("start_status", Exact(event::LE)),
            // A full outbound mailbox raises nothing until LV2 reads it.
            ("status_mbox_full", Exact(0)),
            ("send_answer", Exact(0)),
            ("status_after_send", Exact(event::LE | event::ME)),
            ("out_counts", Exact(1 << 16 | 1)),
            ("status_after_throw", Exact(event::ME)),
            // Le rose while the mask excluded it, and stayed pending.
            ("masked_le_count", Exact(1)),
            ("masked_le_status", Exact(event::LE)),
            ("out_mbox_count", Exact(1)),
            ("start_a_count", Exact(0)),
            ("start_a_status", Exact(0)),
            ("end_a_count", Exact(0)),
            ("end_a_status", Exact(0)),
            ("send_data3", Exact(0x1111_1111)),
            ("throw_data3", Exact(0x3333_3333)),
            ("throw_data2_low", Exact(0x44_4444)),
            ("pad", Exact(0)),
        ],
    },
    Case {
        name: "spu_lr_event",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // A putllc, a getllar to another line and a putlluc reset
            // the reservation by a local action.
            ("count_after_putllc", Exact(0)),
            ("count_after_getllar", Exact(0)),
            ("count_after_putlluc", Exact(0)),
            ("putllc_status", Exact(0)),
            // The PPU's store into the reserved line.
            ("event_status", Exact(event::LR)),
            ("count_after_ack", Exact(0)),
            ("line_word", Exact(0x5A5A_5A5A)),
        ],
    },
    Case {
        name: "spu_signal_notify",
        max_steps: 1_000_000,
        fields: &[
            ("status", Exact(0)),
            // SPU_SIGNAL1_OVERWRITE | SPU_SIGNAL2_OR, read back.
            ("config", Exact(0b10)),
            ("register_number_2", Exact(errno::CELL_EINVAL.code)),
            ("unknown_thread", Exact(errno::CELL_ESRCH.code)),
            ("count1", Exact(1)),
            ("count2", Exact(1)),
            // Register 1 overwrites: 0x10 then 0x20 leaves 0x20.
            ("register1", Exact(0x20)),
            // Register 2 ORs: 0x01 then 0x02 leaves 0x03.
            ("register2", Exact(0x03)),
            ("count1_after", Exact(0)),
            ("count2_after", Exact(0)),
            ("config_of_4", Exact(errno::CELL_EINVAL.code)),
            ("config_of_unknown_thread", Exact(errno::CELL_ESRCH.code)),
        ],
    },
    Case {
        name: "spu_atomic_misaligned_lsa",
        max_steps: 1_000_000,
        fields: &MISALIGNED_LSA_FIELDS,
    },
    Case {
        name: "spu_list_bad_size",
        max_steps: 1_000_000,
        fields: &LIST_BAD_ELEMENT_FIELDS,
    },
    Case {
        name: "spu_list_bad_ea",
        max_steps: 1_000_000,
        fields: &LIST_BAD_ELEMENT_FIELDS,
    },
    Case {
        name: "spu_list_ordered_read",
        max_steps: 1_000_000,
        fields: &[
            ("failed_step", Exact(0)),
            ("failed_rc", Exact(0)),
            ("join", Exact(0)),
            ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
            ("join_status", Exact(0)),
            ("exit_status", Exact(0)),
            ("block", NonZero),
            ("pad0", Exact(0)),
            // The getlb waits for the get ahead of it in its tag group,
            // so it reads the element the get brought in.
            ("barrier_list", Exact(0xF1F1_F1F1)),
            // No fence or barrier orders the getl after the get, so the
            // MFC may read its element before or after the get lands it.
            ("plain_list", Any),
            ("pad1", Exact(0)),
            ("pad2", Exact(0)),
        ],
    },
    Case {
        name: "spu_list_ordering_forms",
        max_steps: 1_000_000,
        fields: &[
            ("failed_step", Exact(0)),
            ("failed_rc", Exact(0)),
            ("join", Exact(0)),
            ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
            ("join_status", Exact(0)),
            ("exit_status", Exact(0)),
            ("block", NonZero),
            ("pad0", Exact(0)),
            // Each of these waits for the get before it, so it reads the
            // element the get brought in.
            ("fence_list", Exact(0xA1A1_A1A1)),
            ("list_behind_barrier_command", Exact(0xB2B2_B2B2)),
            ("barrier_list", Exact(0xD1D1_D1D1)),
            ("plain_list_behind_barrier_list", Exact(0xD2D2_D2D2)),
            ("putb_behind_barrier_list", Exact(0xC3C3_C3C3)),
            // Nothing orders the plain put behind the barrier list get,
            // so it may read its buffer before or after the gather.
            ("plain_put_behind_barrier_list", Any),
            ("pad1", Exact(0)),
            ("pad2", Exact(0)),
        ],
    },
    Case {
        name: "spu_put_source_timing",
        max_steps: 1_000_000,
        fields: &[
            ("failed_step", Exact(0)),
            ("failed_rc", Exact(0)),
            ("join", Exact(0)),
            ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
            ("join_status", Exact(0)),
            ("exit_status", Exact(0)),
            ("block", NonZero),
            ("pad0", Exact(0)),
            // A store within a few spins of a small put's issue reaches
            // it; after 64 spins the MFC has read the source.
            ("small_0_spins", Exact(0x5050_5050)),
            ("small_1_spin", Exact(0x5151_5151)),
            ("small_8_spins", Exact(0x5252_5252)),
            ("small_64_spins", Exact(0xA3A3_A3A3)),
            ("small_512_spins", Exact(0xA4A4_A4A4)),
            // Stores straight after a 16 KB put's issue reach both ends.
            ("large_first", Exact(0x7C7C_7C7C)),
            ("large_last", Exact(0x7C7C_7C7C)),
            ("large_middle", Exact(0xC7C7_C7C7)),
        ],
    },
    Case {
        name: "spu_put_source_progress",
        max_steps: 20_000_000,
        fields: &[
            ("failed_step", Exact(0)),
            ("failed_rc", Exact(0)),
            ("join", Exact(0)),
            ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
            ("join_status", Exact(0)),
            ("exit_status", Exact(0)),
            ("block", NonZero),
            ("pad0", Exact(0)),
            ("spins_32_first", Exact(0x7070_7070)),
            ("spins_32_middle", Exact(0x7070_7070)),
            ("spins_32_last", Exact(0x7070_7070)),
            // The MFC reads a 16 KB put's source front to back: after 128
            // spins it has read the first and middle bytes, and the store
            // still reaches the last.
            ("spins_128_first", Exact(0xC1C1_C1C1)),
            ("spins_128_middle", Exact(0xC1C1_C1C1)),
            ("spins_128_last", Exact(0x7171_7171)),
            ("spins_512_first", Exact(0xC2C2_C2C2)),
            ("spins_512_middle", Exact(0xC2C2_C2C2)),
            ("spins_512_last", Exact(0xC2C2_C2C2)),
            ("spins_2048_first", Exact(0xC3C3_C3C3)),
            ("spins_2048_middle", Exact(0xC3C3_C3C3)),
            ("spins_2048_last", Exact(0xC3C3_C3C3)),
        ],
    },
    Case {
        name: "spu_putb_source_progress",
        max_steps: 20_000_000,
        fields: &[
            ("failed_step", Exact(0)),
            ("failed_rc", Exact(0)),
            ("join", Exact(0)),
            ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
            ("join_status", Exact(0)),
            ("exit_status", Exact(0)),
            ("block", NonZero),
            ("pad0", Exact(0)),
            ("spins_32_first", Exact(0x7070_7070)),
            ("spins_32_middle", Exact(0x7070_7070)),
            ("spins_32_last", Exact(0x7070_7070)),
            // A put with a tag barrier reads its source front to back, as
            // a plain put does.
            ("spins_128_first", Exact(0xC1C1_C1C1)),
            ("spins_128_middle", Exact(0xC1C1_C1C1)),
            ("spins_128_last", Exact(0x7171_7171)),
            ("spins_512_first", Exact(0xC2C2_C2C2)),
            ("spins_512_middle", Exact(0xC2C2_C2C2)),
            ("spins_512_last", Exact(0xC2C2_C2C2)),
            ("spins_2048_first", Exact(0xC3C3_C3C3)),
            ("spins_2048_middle", Exact(0xC3C3_C3C3)),
            ("spins_2048_last", Exact(0xC3C3_C3C3)),
        ],
    },
    Case {
        name: "spu_put_source_rate",
        max_steps: 20_000_000,
        fields: &PUT_SOURCE_RATE_FIELDS,
    },
];

/// spu_put_source_rate's payload: per stored-over offset (0x80, 0x200,
/// 0x800, 0x2000) and spin count (0, 4, 16, 64, 256), whether the 16 KB
/// put wrote its old bytes (0xC5) or the store's (0x5C) there.
const PUT_SOURCE_RATE_FIELDS: [(&str, Expect); 28] = {
    const OLD: Expect = Exact(0xC5C5_C5C5);
    const NEW: Expect = Exact(0x5C5C_5C5C);
    [
        ("failed_step", Exact(0)),
        ("failed_rc", Exact(0)),
        ("join", Exact(0)),
        ("join_cause", Exact(group_join_cause::ALL_THREADS_EXIT)),
        ("join_status", Exact(0)),
        ("exit_status", Exact(0)),
        ("block", NonZero),
        ("pad0", Exact(0)),
        ("at_0x80_spins_0", NEW),
        ("at_0x80_spins_4", NEW),
        ("at_0x80_spins_16", NEW),
        ("at_0x80_spins_64", OLD),
        ("at_0x80_spins_256", OLD),
        ("at_0x200_spins_0", NEW),
        ("at_0x200_spins_4", NEW),
        ("at_0x200_spins_16", NEW),
        ("at_0x200_spins_64", OLD),
        ("at_0x200_spins_256", OLD),
        ("at_0x800_spins_0", NEW),
        ("at_0x800_spins_4", NEW),
        ("at_0x800_spins_16", NEW),
        ("at_0x800_spins_64", OLD),
        ("at_0x800_spins_256", OLD),
        ("at_0x2000_spins_0", NEW),
        ("at_0x2000_spins_4", NEW),
        ("at_0x2000_spins_16", NEW),
        ("at_0x2000_spins_64", NEW),
        ("at_0x2000_spins_256", OLD),
    ]
};

/// The payload of spu_list_bad_size and spu_list_bad_ea, in the order
/// ppu/main.c lists. The list's second element raises a DMA alignment
/// fault, so the group's exception queue receives the exception event,
/// the SPU never passes its tag wait, and the PPU terminates the group.
/// Only the first element reaches the buffer.
const LIST_BAD_ELEMENT_FIELDS: [(&str, Expect); 28] = [
    ("failed_step", Exact(0)),
    ("failed_rc", Exact(0)),
    ("receive", Exact(0)),
    ("pad0", Exact(0)),
    (
        "source_hi",
        Exact((group_event::GROUP_EXCEPTION_KEY >> 32) as u32),
    ),
    ("source_lo", Exact(group_event::GROUP_EXCEPTION_KEY as u32)),
    // The group and thread ids carry a system-wide serial on the console.
    ("data1_group", Any),
    ("data1_thread", Any),
    // The tag wait's SPU_NPC, as the console capture holds it.
    ("data2_npc", Exact(0x238)),
    ("data2_cause", Exact(group_event::EXCEPTION_DMA_ALIGNMENT)),
    // An alignment fault reports no address.
    ("data3_hi", Exact(0)),
    ("data3_lo", Exact(0)),
    ("terminate", Exact(0)),
    ("join", Exact(0)),
    ("join_cause", Exact(group_join_cause::TERMINATED)),
    // TERMINATE_STATUS.
    ("join_status", Exact(0x7E57)),
    ("disconnect", Exact(0)),
    ("group_destroy", Exact(0)),
    ("queue_destroy", Exact(0)),
    ("pad1", Exact(0)),
    ("group_id", Any),
    ("thread_id", Any),
    ("buffer", NonZero),
    ("pad2", Exact(0)),
    // Element 1's first word: the LS address of `src`.
    ("element1", NonZero),
    ("element2", Exact(0)),
    ("element2_plus_4", Exact(0)),
    ("element3", Exact(0)),
];

/// spu_atomic_misaligned_lsa's payload: a status and the three atomic
/// statuses, the SPU's 256-byte buffer after its getllar, then the two
/// 128-byte lines after the putllc and the putlluc.
const MISALIGNED_LSA_FIELDS: [(&str, Expect); 132] = misaligned_lsa_fields();

/// The payload byte at `offset` within the three data regions.
///
/// The buffer starts as `i ^ 0x55`; the getllar replaces its first line
/// with the main-storage line `0x80 + i`. The SPU then adds one to every
/// byte, and the putllc and putlluc each store one buffer line.
const fn misaligned_lsa_byte(offset: usize) -> u8 {
    /// The buffer byte at `i` after the getllar.
    const fn after_getllar(i: usize) -> u8 {
        if i < 128 {
            (0x80 + i) as u8
        } else {
            (i ^ 0x55) as u8
        }
    }
    if offset < 256 {
        after_getllar(offset)
    } else if offset < 384 {
        after_getllar(offset - 256).wrapping_add(1)
    } else {
        after_getllar(offset - 384 + 128).wrapping_add(1)
    }
}

const fn misaligned_lsa_fields() -> [(&'static str, Expect); 132] {
    let mut fields = [("", Any); 132];
    fields[0] = ("status", Exact(0));
    fields[1] = ("getllar_status", Exact(MFC_ATOMIC_STAT_G));
    // A putllc that holds its reservation reports success, 0.
    fields[2] = ("putllc_status", Exact(0));
    fields[3] = ("putlluc_status", Exact(MFC_ATOMIC_STAT_U));
    let mut word = 0;
    while word < 128 {
        let at = word * 4;
        let value = u32::from_be_bytes([
            misaligned_lsa_byte(at),
            misaligned_lsa_byte(at + 1),
            misaligned_lsa_byte(at + 2),
            misaligned_lsa_byte(at + 3),
        ]);
        let name = if word < 64 {
            "buffer"
        } else if word < 96 {
            "line1"
        } else {
            "line2"
        };
        fields[4 + word] = (name, Exact(value));
        word += 1;
    }
    fields
}
