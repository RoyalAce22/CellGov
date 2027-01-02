//! A supervisor program that loads an SPU program in the area of an enabled
//! SPE, starts it, stops it and reads what it left.

use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{
    SPU_NPC_OFFSET, SPU_RD_IN_MBOX, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};
use cellgov_ps3_abi::hw::spu_area::{SPU_CHNL_CNT_OFFSET, SPU_CHNL_INDEX_OFFSET};
use cellgov_ps3_abi::lv1::call::{
    CONFIGURE_IRQ_STATE_BITMAP, CONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT, SET_SPE_INTERRUPT_MASK,
};
use cellgov_ps3_abi::lv1::end_of_interrupt::END_OF_INTERRUPT_NOT_PENDING_R3;

use super::*;

/// The local store address where each SPU program starts.
pub(super) const START: u32 = 0x100;

/// The offset of `SPU_Out_Intr_Mbox` in the page of [`CONTROL`]
/// [CBEA p:231 s:15.12].
pub(super) const OUT_INTR_MBOX: u32 = 0;

/// The offsets of the problem state registers in the page of [`PROBLEM`].
const OUT_MBOX: u32 = 0x4;
pub(super) const IN_MBOX: u32 = 0xC;
pub(super) const MBOX_STAT: u32 = 0x14;
pub(super) const RUN_CNTL: u32 = 0x1C;
pub(super) const STATUS: u32 = 0x24;
pub(super) const NPC: u32 = SPU_NPC_OFFSET & 0xFFF;

/// The kernel's load of `SPU_Status` that waits for the program it started.
/// It keeps only R. [OFW-4.93 lv2_kernel a:0x8000000000036F1C-0x8000000000036F24]
const STATUS_WAIT: u64 = 0x8000_0000_0003_6F1C;

/// `il rt, value` [SPU-ISA p:52 s:4].
pub(super) fn spu_il(rt: u32, value: u32) -> u32 {
    0x081 << 23 | value << 7 | rt
}

/// `stqa rt, at` [SPU-ISA p:38 s:3].
pub(super) fn spu_stqa(rt: u32, at: u32) -> u32 {
    0x041 << 23 | (at >> 2) << 7 | rt
}

/// `rdch rt, channel` [SPU-ISA p:248 s:11].
pub(super) fn spu_rdch(rt: u32, channel: u8) -> u32 {
    0x00D << 21 | u32::from(channel) << 7 | rt
}

/// `wrch channel, rt` [SPU-ISA p:250 s:11].
pub(super) fn spu_wrch(channel: u8, rt: u32) -> u32 {
    0x10D << 21 | u32::from(channel) << 7 | rt
}

/// `br` to itself [SPU-ISA p:174 s:7].
pub(super) const SPU_LOOP: u32 = 0x064 << 23;

/// `stop 0x2A` [SPU-ISA p:238 s:10], and the `SPU_Status` word after it
/// [CBEA p:94 s:8.5.2].
pub(super) const SPU_STOP: u32 = 0x2A;
pub(super) const STOPPED: u64 = 0x2A << 16 | 0b10;

/// `heq r0, r0`, whose condition always holds [SPU-ISA p:150 s:7].
pub(super) const SPU_HALT: u32 = 0x3D8 << 21;

impl Program {
    /// Stores `code` from [`START`] in the local store, and starts it as
    /// the kernel does. [OFW-4.93 lv2_kernel a:0x8000000000043CD0-0x8000000000043D2C]
    pub(super) fn start_spu(&mut self, code: &[u32]) {
        self.store_spu_code(code);
        self.push([li(10, START), stw(10, PROBLEM, NPC)]);
        self.push([li(10, 1), stw(10, PROBLEM, RUN_CNTL)]);
    }

    /// Stores `code` from [`START`] in the local store.
    pub(super) fn store_spu_code(&mut self, code: &[u32]) {
        for (at, word) in (START..).step_by(4).zip(code) {
            self.push([lis(10, word >> 16), ori(10, 10, word & 0xFFFF)]);
            self.push([stw(10, LS, at)]);
        }
    }

    /// Loads `SPU_Status` until R is 0.
    pub(super) fn wait_for_stop(&mut self) {
        let again = self.next();
        self.at_site(STATUS_WAIT, lwz(8, PROBLEM, STATUS));
        // andi. r8, r8, 1; bne again
        self.push([0x7000_0000 | (8 << 21) | (8 << 16) | 1]);
        let back = again.wrapping_sub(self.next()) as u32 & 0xFFFC;
        self.push([0x4082_0000 | back]);
    }

    /// Loads `SPU_Mbox_Stat` until the outbound interrupt mailbox holds a
    /// message. Bits 8:15 count it [CBEA p:100 s:8.6.3].
    pub(super) fn wait_for_interrupt_message(&mut self) {
        let again = self.next();
        // lwz; andis. r9, r8, 1; beq again
        self.push([lwz(8, PROBLEM, MBOX_STAT), 0x7509_0001]);
        let back = again.wrapping_sub(self.next()) as u32 & 0xFFFC;
        self.push([0x4182_0000 | back]);
    }

    /// The words that the program sent to the console, and the runtime where
    /// it stops.
    pub(super) fn words(mut self) -> (Vec<u64>, Runtime) {
        self.push(hypercall(STOP_CALL));
        let rt = self.stopped_runtime();
        let text = rt.hypervisor().console_text();
        let words = text.as_chunks::<8>().0.iter();
        let words = words.map(|word| u64::from_be_bytes(*word)).collect();
        (words, rt)
    }
}

/// A program that runs an SPU program which stores a quadword and stops. It
/// sends the status, the next PC and a doubleword of the quadword.
fn stores_and_stops() -> Program {
    let mut program = Program::new();
    program.start_spu(&[spu_il(3, 0x1234), spu_stqa(3, 0x200), SPU_STOP]);
    program.wait_for_stop();
    program.send_load(None, lwz(8, PROBLEM, STATUS));
    program.send_load(None, lwz(8, PROBLEM, NPC));
    program.send_load(None, ld(8, LS, 0x208));
    program
}

#[test]
fn a_started_spu_runs_to_its_stop_and_shows_its_status_and_its_bytes() {
    let (words, _) = stores_and_stops().words();
    let expected = [STOPPED, u64::from(START) + 12, 0x1234_0000_1234];
    assert_eq!(words, expected, "{words:x?}");
}

/// The writes of `message` to `channel` of the SPU.
pub(super) fn spu_send(channel: u8, message: u32) -> [u32; 2] {
    [spu_il(3, message), spu_wrch(channel, 3)]
}

/// A program whose SPU writes both outbound mailboxes, and then waits to
/// write the first one again. It sends each message and the counts.
fn takes_each_message() -> Program {
    let mut program = Program::new();
    let code = [
        &spu_send(SPU_WR_OUT_MBOX, 0x11)[..],
        &spu_send(SPU_WR_OUT_INTR_MBOX, 0x22),
        &spu_send(SPU_WR_OUT_MBOX, 0x33),
        &[SPU_STOP],
    ];
    program.start_spu(&code.concat());
    program.wait_for_interrupt_message();
    let counts = lwz(8, PROBLEM, MBOX_STAT);
    program.send_load(None, counts);
    program.send_load(None, lwz(8, PROBLEM, OUT_MBOX));
    // The load frees the mailbox, so the SPU writes its last message and
    // stops.
    program.wait_for_stop();
    program.send_load(None, counts);
    program.send_load(None, lwz(8, PROBLEM, OUT_MBOX));
    program.send_load(None, counts);
    program.send_load(None, ld(8, CONTROL, OUT_INTR_MBOX));
    program.send_load(None, counts);
    program
}

#[test]
fn the_kernel_takes_each_outbound_message_once_and_sees_the_counts_fall_to_0() {
    let (words, _) = takes_each_message().words();
    // [CBEA p:100 s:8.6.3] Bits 8:15 and 24:31 count the messages, and bits
    // 16:23 count the four free inbound entries.
    let expected = [0x1_0401, 0x11, 0x1_0401, 0x33, 0x1_0400, 0x22, 0x400];
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn a_message_in_the_interrupt_mailbox_sends_the_masked_mailbox_interrupt() {
    const SHADOW: u32 = 30;
    let copy = ld(8, SHADOW, 0x150);
    let mut program = Program::new();
    program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
    // The mask that the kernel sets for class 2: H, S and M.
    program.push([mr(3, 26), li(4, 2), li(5, 7)]);
    program.push(hypercall(SET_SPE_INTERRUPT_MASK));
    program.send_load(None, copy);
    let [message, write] = spu_send(SPU_WR_OUT_INTR_MBOX, 0x22);
    program.start_spu(&[message, write, SPU_LOOP]);
    program.wait_for_interrupt_message();
    program.send_load(None, copy);
    program.send_load(None, ld(8, CONTROL, OUT_INTR_MBOX));
    program.push([mr(3, 26), li(4, 2), li(5, 1), li(6, 0)]);
    program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
    program.send_load(None, copy);
    let (words, rt) = program.words();
    // M, and the threshold bit B of an empty inbound mailbox
    // [CBEA p:276 s:21.7.3].
    assert_eq!(words, [0, 0x11, 0x22, 0x10], "{words:x?}");

    let ports = rt.hypervisor().groups().interrupt().ports();
    let outlets = game_os_spe_call("4.93", TYPE_0_SC).unwrap().outlets;
    let pending = outlets.map(|outlet| ports.is_pending(outlet));
    assert_eq!(pending, [false, false, true]);
}

#[test]
fn two_runs_of_the_same_program_give_the_same_state() {
    let programs = [
        super::command::gets_and_puts,
        stores_and_stops,
        takes_each_message,
    ];
    for program in programs {
        let [first, second] = [(); 2].map(|()| {
            let (words, rt) = program().words();
            let hashes = [
                rt.sync_state_hash(),
                rt.committed_memory_hash(),
                rt.observable_hash(),
            ];
            (words, hashes, rt.time())
        });
        assert_eq!(first, second);
    }
}

#[test]
fn a_stop_request_stops_a_running_spu_and_a_later_start_continues_it() {
    let mut program = Program::new();
    program.start_spu(&[spu_il(3, 1), SPU_LOOP]);
    let read_run_bit = |program: &mut Program| {
        program.at_site(STATUS_WAIT, lwz(8, PROBLEM, STATUS));
        // andi. r8, r8, 1
        program.push([0x7000_0000 | (8 << 21) | (8 << 16) | 1]);
        program.push(send_r8());
    };
    read_run_bit(&mut program);
    // The SPU ignores a store of SPU_NPC while it runs [CBEA p:95 s:8.5.3].
    program.push([li(10, 0x40), stw(10, PROBLEM, NPC)]);
    program.push([li(10, 0), stw(10, PROBLEM, RUN_CNTL)]);
    read_run_bit(&mut program);
    program.send_load(None, lwz(8, PROBLEM, NPC));
    program.push([li(10, 1), stw(10, PROBLEM, RUN_CNTL)]);
    read_run_bit(&mut program);
    // Stop it again, and replace the program. The next start continues at the
    // second word with r3 = 1. A start at the first word would store 2.
    program.push([li(10, 0), stw(10, PROBLEM, RUN_CNTL)]);
    program.store_spu_code(&[spu_il(3, 2), spu_stqa(3, 0x200), SPU_STOP]);
    program.push([li(10, 1), stw(10, PROBLEM, RUN_CNTL)]);
    program.wait_for_stop();
    program.send_load(None, ld(8, LS, 0x200));
    let (words, _) = program.words();
    let expected = [1, 0, u64::from(START) + 4, 1, 0x1_0000_0001];
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn an_spu_that_waits_for_a_message_runs_on_with_the_message() {
    let mut program = Program::new();
    program.start_spu(&[
        spu_rdch(4, SPU_RD_IN_MBOX),
        spu_stqa(4, 0x200),
        spu_rdch(4, SPU_RD_IN_MBOX),
    ]);
    // The message comes after the SPU waits for it: load SPU_Status until W
    // is 1. The site is the kernel's, and the load gets the whole word.
    let waits = program.next();
    program.at_site(STATUS_WAIT, lwz(8, PROBLEM, STATUS));
    // andi. r8, r8, 8; beq waits
    program.push([0x7000_0000 | (8 << 21) | (8 << 16) | 8]);
    let back = waits.wrapping_sub(program.next()) as u32 & 0xFFFC;
    program.push([0x4182_0000 | back]);
    program.push([li(10, 0x77), stw(10, PROBLEM, IN_MBOX)]);
    // The first read empties the mailbox, and the second one waits.
    let again = program.next();
    program.push([lwz(8, PROBLEM, MBOX_STAT)]);
    // cmpwi r8, 0x400; bne again
    program.push([0x2C08_0400]);
    let back = again.wrapping_sub(program.next()) as u32 & 0xFFFC;
    program.push([0x4082_0000 | back]);
    for _ in 0..4 {
        program.push([li(8, 0)]);
        program.push(send_r8());
    }
    program.send_load(None, ld(8, LS, 0x200));
    let (words, rt) = program.words();
    assert_eq!(words[4..], [0x77 << 32], "{words:x?}");
    let at = GuestAddr::new(AREA + 0x4_4024);
    let status = rt.memory().read(ByteRange::new(at, 4).unwrap()).unwrap();
    // [CBEA p:94 s:8.5.2] W, bit 28, is 1 while the SPU waits on a channel.
    assert_eq!(status[..], [0, 0, 0, 0b1001]);
}

#[test]
fn a_stop_sends_its_masked_interrupt_once_until_a_clear_of_the_status() {
    const SHADOW: u32 = 30;
    let mut program = Program::new();
    program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
    let copy = ld(8, SHADOW, 0x150);
    let start_again = [li(10, 1), stw(10, PROBLEM, RUN_CNTL)];
    // The clear of H and S leaves the threshold bit, which the mask below
    // does not hold.
    let clear = |program: &mut Program| {
        program.push([mr(3, 26), li(4, 2), li(5, 6), li(6, 0)]);
        program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
        program.send_load(None, copy);
    };
    program.start_spu(&[SPU_STOP, SPU_STOP, SPU_HALT, SPU_STOP]);
    program.wait_for_stop();
    // No mask holds S yet, so the stop sent no interrupt.
    program.send_load(None, copy);
    clear(&mut program);
    // The mask that the kernel sets for class 2: H, S and M.
    program.push([mr(3, 26), li(4, 2), li(5, 7)]);
    program.push(hypercall(SET_SPE_INTERRUPT_MASK));
    // The stop sends its interrupt. The halt sets H and sends no second one
    // [CBEA p:273 s:21.7], so the copy lacks H.
    for _ in 0..2 {
        program.push(start_again);
        program.wait_for_stop();
        program.send_load(None, copy);
    }
    clear(&mut program);
    program.push(start_again);
    program.wait_for_stop();
    program.send_load(None, copy);
    let (words, rt) = program.words();
    // S and the threshold bit B of an empty mailbox [CBEA p:276 s:21.7.3].
    let expected = [0, 0x10, 0x12, 0x12, 0x10, 0x12];
    assert_eq!(words, expected, "{words:x?}");

    let groups = rt.hypervisor().groups();
    let pending = |outlet| groups.interrupt().ports().is_pending(outlet);
    let outlets = game_os_spe_call("4.93", TYPE_0_SC).unwrap().outlets;
    assert_eq!(outlets.map(pending), [false, false, true]);
}

#[test]
fn a_kernel_store_that_empties_the_mailbox_sends_the_masked_threshold_interrupt() {
    // The SPU does not run here, so only the store of the kernel can send.
    const SHADOW: u32 = 30;
    /// The threshold bit B of class 2 [CBEA p:276 s:21.7.3].
    const THRESHOLD: u32 = 0x10;
    let (index, count) = (
        SPU_CHNL_INDEX_OFFSET as u32 & 0xFFF,
        SPU_CHNL_CNT_OFFSET as u32 & 0xFFF,
    );
    let copy = ld(8, SHADOW, 0x150);
    let mut program = Program::new();
    program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
    // With a message in the mailbox, the clear leaves the bit at 0, and the
    // mask then sends nothing.
    program.push([li(10, 0x77), stw(10, PROBLEM, IN_MBOX)]);
    program.push([mr(3, 26), li(4, 2), li(5, THRESHOLD), li(6, 0)]);
    program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
    program.push([mr(3, 26), li(4, 2), li(5, THRESHOLD)]);
    program.push(hypercall(SET_SPE_INTERRUPT_MASK));
    program.send_load(None, copy);
    // The count 0 removes the message. The bit is set below the threshold
    // [CBEA p:268 s:21.5.3], and a masked bit sends [CBEA p:273 s:21.7].
    let channel = u32::from(SPU_RD_IN_MBOX);
    program.push([li(10, channel), std(10, CONTROL, index)]);
    program.push([li(10, 0), std(10, CONTROL, count)]);
    program.send_load(None, copy);
    let (words, rt) = program.words();
    assert_eq!(words, [0, u64::from(THRESHOLD)], "{words:x?}");

    let ports = rt.hypervisor().groups().interrupt().ports();
    let outlets = game_os_spe_call("4.93", TYPE_0_SC).unwrap().outlets;
    let pending = outlets.map(|outlet| ports.is_pending(outlet));
    assert_eq!(pending, [false, false, true]);
}

/// The offset of the class 2 status in the SPE's shadow page.
const SHADOW_STATUS_2: u32 = 0x150;

/// The class 2 status bits M and B: a message in the outbound interrupt
/// mailbox, and an empty inbound mailbox [CBEA p:276 s:21.7.3].
const MAILBOX: u32 = 0x1;
const MAILBOX_AND_THRESHOLD: u64 = 0x11;
const THRESHOLD_ONLY: u64 = 0x10;

/// The mask that the kernel sets for class 2: H, S and M.
const KERNEL_MASK: u32 = 7;

/// The plug of the class 2 outlet, and the high half of the real address of
/// the interrupt state bitmap. The mask of the bitmap stays 0.
const PLUG: u32 = 20;
const BITMAP_HIGH: u32 = 0x1;

/// The register that holds the address of the shadow page.
const SHADOW: u32 = 30;

impl Program {
    /// Connects the class 2 outlet of the SPE to [`PLUG`] of thread 0.
    fn connect_class_2(&mut self) {
        let outlet = game_os_spe_call("4.93", TYPE_0_SC).unwrap().outlets[2];
        self.push([li(3, 1), li(4, 0), lis(5, BITMAP_HIGH)]);
        self.push(hypercall(CONFIGURE_IRQ_STATE_BITMAP));
        self.push([li(3, 1), li(4, 0), li(5, PLUG)]);
        self.push([li(6, u32::try_from(outlet).unwrap()), li(7, 0)]);
        self.push(hypercall(CONNECT_IRQ_PLUG_EXT));
        self.send_r3();
    }

    fn send_r3(&mut self) {
        self.push([mr(8, 3)]);
        self.push(send_r8());
    }

    fn mask_class_2(&mut self, mask: u32) {
        self.push([mr(3, 26), li(4, 2), li(5, mask)]);
        self.push(hypercall(SET_SPE_INTERRUPT_MASK));
    }

    /// Clears M, and sends the status in the shadow page.
    fn clear_mailbox_bit(&mut self) {
        self.push([mr(3, 26), li(4, 2), li(5, MAILBOX), li(6, 0)]);
        self.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
        self.send_load(None, ld(8, SHADOW, SHADOW_STATUS_2));
    }

    /// Ends the interrupt of the class 2 outlet, and sends r3: 0 for an
    /// outlet that held an event.
    fn end_interrupt(&mut self) {
        self.push([li(3, 1), li(4, 0), li(5, PLUG)]);
        self.push(hypercall(END_OF_INTERRUPT_EXT));
        self.send_r3();
    }

    /// Runs an SPU program that writes `messages` to its interrupt mailbox,
    /// with the class 2 outlet on a plug and the kernel's mask. The kernel
    /// then ends the interrupt of the first message with the mask 0, so the
    /// outlet holds no event while the message waits.
    fn with_ended_mailbox_interrupt(messages: &[u32]) -> Self {
        let mut program = Self::new();
        program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
        program.connect_class_2();
        program.mask_class_2(KERNEL_MASK);
        let sends = messages
            .iter()
            .flat_map(|&message| spu_send(SPU_WR_OUT_INTR_MBOX, message));
        let code: Vec<u32> = sends.chain([SPU_LOOP]).collect();
        program.start_spu(&code);
        program.wait_for_interrupt_message();
        program.mask_class_2(0);
        program.end_interrupt();
        program.end_interrupt();
        // The SPU sent its packet for this status already, so the mask sends
        // none [CBEA p:273 s:21.7].
        program.mask_class_2(KERNEL_MASK);
        program.end_interrupt();
        program
    }
}

/// The words of [`Program::with_ended_mailbox_interrupt`]: the connect, the
/// end of the first interrupt, and two ends with no event.
const ENDED: [u64; 4] = [
    0,
    0,
    END_OF_INTERRUPT_NOT_PENDING_R3,
    END_OF_INTERRUPT_NOT_PENDING_R3,
];

/// One order of the kernel's loads, clears and ends while the SPU runs the
/// program of [`Program::with_ended_mailbox_interrupt`].
struct MailboxOrder {
    name: &'static str,
    messages: &'static [u32],
    kernel: fn(&mut Program),
    /// The words after [`ENDED`].
    words: &'static [u64],
}

fn clear_then_end(program: &mut Program) {
    program.clear_mailbox_bit();
    program.end_interrupt();
}

/// The first load lets the SPU write its second message before the clear.
fn load_twice_around_a_clear(program: &mut Program) {
    let load = ld(8, CONTROL, OUT_INTR_MBOX);
    program.send_load(None, load);
    program.wait_for_interrupt_message();
    program.clear_mailbox_bit();
    program.end_interrupt();
    program.send_load(None, load);
    program.clear_mailbox_bit();
}

fn load_and_clear_then_end(program: &mut Program) {
    // The outlet holds the event of the message again.
    program.clear_mailbox_bit();
    program.send_load(None, ld(8, CONTROL, OUT_INTR_MBOX));
    program.clear_mailbox_bit();
    program.end_interrupt();
    program.end_interrupt();
}

fn clear_then_end_three_times(program: &mut Program) {
    program.clear_mailbox_bit();
    // Each end finds the event that the one before it gave.
    for _ in 0..3 {
        program.end_interrupt();
    }
}

#[test]
fn each_order_of_load_clear_and_end_gives_the_outlet_the_events_of_the_mailbox() {
    let rows = [
        MailboxOrder {
            name: "a clear before the load keeps the bit and sends again",
            messages: &[0x22],
            kernel: clear_then_end,
            words: &[MAILBOX_AND_THRESHOLD, 0],
        },
        MailboxOrder {
            name: "a second message between the load and the clear keeps the bit",
            messages: &[0x22, 0x33],
            kernel: load_twice_around_a_clear,
            words: &[0x22, MAILBOX_AND_THRESHOLD, 0, 0x33, THRESHOLD_ONLY],
        },
        MailboxOrder {
            name: "an end after the load and the clear gives no event",
            messages: &[0x22],
            kernel: load_and_clear_then_end,
            words: &[
                MAILBOX_AND_THRESHOLD,
                0x22,
                THRESHOLD_ONLY,
                0,
                END_OF_INTERRUPT_NOT_PENDING_R3,
            ],
        },
        MailboxOrder {
            name: "an end while the message waits gives another event",
            messages: &[0x22],
            kernel: clear_then_end_three_times,
            words: &[MAILBOX_AND_THRESHOLD, 0, 0, 0],
        },
    ];
    for row in rows {
        let mut program = Program::with_ended_mailbox_interrupt(row.messages);
        (row.kernel)(&mut program);
        let (words, _) = program.words();
        let (ended, after) = words.split_at(ENDED.len());
        assert_eq!(ended, ENDED, "{}: {words:x?}", row.name);
        assert_eq!(after, row.words, "{}: {words:x?}", row.name);
    }
}
