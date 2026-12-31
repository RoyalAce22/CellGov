//! A supervisor program that destructs an enabled SPE, enables another one
//! on the same physical SPU, and reads what lv1's reset left.

use cellgov_ps3_abi::hw::spu::{
    event, MFC_CMD, MFC_RD_ATOMIC_STAT, MFC_RD_LIST_STALL_STAT, MFC_RD_TAG_MASK, MFC_RD_TAG_STAT,
    MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE, SPU_RD_DEC, SPU_RD_EVENT_MASK, SPU_RD_EVENT_STAT,
    SPU_RD_IN_MBOX, SPU_RD_SIG_NOTIFY_1, SPU_RD_SIG_NOTIFY_2, SPU_RD_SRR0, SPU_WR_DEC,
    SPU_WR_EVENT_MASK, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX, SPU_WR_SRR0,
};

use super::command::acknowledges_an_unread_stall;
use super::run::{
    spu_rdch, spu_send, spu_stqa, IN_MBOX, MBOX_STAT, NPC, OUT_INTR_MBOX, SPU_LOOP, SPU_STOP,
    START, STATUS, STOPPED,
};
use super::translation::SMALL_PAGE_FLAGS;
use super::*;

/// The offset of `SPU_Cfg` in the page of [`CONTROL`], and of
/// `Prxy_QueryMask` in the page of [`PROXY`].
const CONFIG: u32 = 0x78;
const QUERY_MASK: u32 = 0x21C;

/// The page of the area with `SPU_Sig_Notify_1`, and the register's offset
/// in it [CBEA p:102 s:8.7.1].
const SIGNAL_PAGE: u32 = 0x5_4000;
const SIGNAL: u32 = 0xC;

/// The kernel's loads of `MFC_CNTL` and `SPU_Cfg`, which keep the bits that
/// the model gives. [OFW-4.93 lv2_kernel a:0x8000000000036C38-0x8000000000036C44]
/// [OFW-4.93 lv2_kernel a:0x8000000000037204-0x800000000003720C]
const MFC_CNTL_LOAD: u64 = 0x8000_0000_0003_6C38;
const CONFIG_LOAD: u64 = 0x8000_0000_0003_7204;

impl Program {
    /// Destructs the enabled SPE, and enables another one on the same
    /// physical SPU with the same pages.
    fn replace_spe(&mut self) {
        // mfmsr r24; xori r24, r24, MSR_DR; mtmsrd r24; isync
        self.push([
            0x7C00_00A6 | (24 << 21),
            0x6800_0000 | (24 << 21) | (24 << 16) | MSR_DR as u32,
            0x7C00_0164 | (24 << 21),
            0x4C00_012C,
        ]);
        for n in 1..=EXTRA_PAGE {
            self.push([li(5, 0), li(6, 0)]);
            self.write_entry(n);
        }
        // The second SPE is there before the first goes, because no SPE
        // construct after a destruct gets an answer.
        self.construct();
        self.push([mr(27, 6), mr(30, 8), mr(28, 9), mr(3, 26)]);
        self.push(hypercall(DESTRUCT_LOGICAL_SPE));
        self.push([mr(6, 27), mr(8, 30), mr(9, 28)]);
        self.enable_and_map();
        self.push([
            ori(9, 24, MSR_DR as u32),
            0x7C00_0164 | (9 << 21),
            0x4C00_012C,
        ]);
    }

    fn select_channel(&mut self, channel: u8) {
        self.push([li(10, channel.into()), std(10, CONTROL, INDEX)]);
    }

    /// Runs an SPU program that writes channels, and then stores to the
    /// registers of the area. The supervisor program sends the console the
    /// first message of the interrupt mailbox and an old SLB entry. The second
    /// message stays in the mailbox.
    ///
    /// The signal sets the count of the event status, and the immediate tag
    /// update sets the count of the tag status. So the reset has to take
    /// both counts to 0.
    fn use_spu(&mut self) {
        let code = [
            spu_send(MFC_WR_TAG_MASK, 0x155),
            spu_send(MFC_WR_TAG_UPDATE, 0),
            spu_send(SPU_WR_EVENT_MASK, event::S1),
            spu_send(SPU_WR_SRR0, 0x180),
            spu_send(SPU_WR_DEC, 0x7FFF),
            spu_send(SPU_WR_OUT_MBOX, 0x11),
            spu_send(SPU_WR_OUT_INTR_MBOX, 0x22),
            spu_send(SPU_WR_OUT_INTR_MBOX, 0x33),
            [SPU_STOP, SPU_STOP],
        ];
        self.start_spu(&code.concat());
        self.wait_for_interrupt_message();
        self.send_load(None, ld(8, CONTROL, OUT_INTR_MBOX));
        self.wait_for_stop();
        self.write_slb_entry(0, ESID_EA | SLB_V, SMALL_PAGE_FLAGS);
        self.map_extra(SIGNAL_PAGE);
        self.push([
            li(10, 0x51),
            stw(10, EXTRA, SIGNAL),
            stw(10, PROBLEM, IN_MBOX),
            li(10, 5),
            stw(10, PROXY, QUERY_MASK),
            li(10, 3),
            std(10, CONTROL, CONFIG),
            li(10, 4),
            std(10, CONTROL, PRIV_CNTL),
            li(10, 0x7FFF),
            std(10, CONTROL, STORAGE_LIMIT),
            // Sc of MFC_CNTL.
            li(10, 1),
            std(10, MFC, 0),
        ]);
        self.select_channel(SPU_RD_EVENT_STAT);
        self.push([li(10, event::S1), std(10, CONTROL, DATA)]);
    }
}

#[test]
fn a_later_spe_reads_the_state_that_lv1s_reset_left_in_the_spu() {
    let mut program = Program::new();
    program.use_spu();
    program.replace_spe();

    program.send_load(None, lwz(8, PROBLEM, STATUS));
    program.send_load(None, lwz(8, PROBLEM, NPC));
    program.send_load(None, lwz(8, PROBLEM, MBOX_STAT));
    program.send_load(Some(MFC_CNTL_LOAD), ld(8, MFC, 0));
    program.send_load(Some(CONFIG_LOAD), ld(8, CONTROL, CONFIG));
    program.send_load(None, ld(8, CONTROL, PRIV_CNTL));
    program.send_load(None, ld(8, CONTROL, STORAGE_LIMIT));
    program.send_load(None, ld(8, CONTROL, INDEX));
    program.send_load(None, ld(8, CONTROL, OUT_INTR_MBOX));
    program.send_load(None, lwz(8, PROXY, QUERY_MASK));
    program.push([li(10, 0), std(10, SLB, SLB_INDEX)]);
    program.send_load(None, ld(8, SLB, SLB_ESID));
    program.send_load(None, ld(8, LS, START));
    program.push([mr(3, 26), li(4, 2)]);
    program.push(hypercall(GET_SPE_INTERRUPT_STATUS));
    program.push([mr(8, 4)]);
    program.push(send_r8());
    // Facts: `topic:hw.spu.area_reset`, `hw.spu.area_enable.slb_reset`.
    let registers = [
        // The status of the SPU's own stop.
        STOPPED,
        0,
        // No message, and four free inbound entries [CBEA p:100 s:8.6.3].
        0x400,
        // Q: the queues are empty and run [CBEA p:229 s:15.10].
        0x4000,
        0,
        0,
        0x3_FFFF,
        30,
        // The reset takes the second message, and the empty mailbox gives it
        // again.
        0x33,
        5,
        0,
        // The first two words of the SPU program.
        u64::from(spu_send(MFC_WR_TAG_MASK, 0x155)[0]) << 32
            | u64::from(spu_send(MFC_WR_TAG_MASK, 0x155)[1]),
        // The threshold bit of the empty inbound mailbox, without the S of
        // the stop [CBEA p:276 s:21.7.3].
        0x10,
    ];

    let channels = [
        (SPU_RD_EVENT_STAT, COUNT, 0),
        // S1 is the kept event. The reset adds Le and Me, because it frees
        // both outbound mailboxes [CBEA p:161 s:9.12.6] [CBEA p:162 s:9.12.7].
        (
            SPU_RD_EVENT_STAT,
            DATA,
            u64::from(event::S1 | event::LE | event::ME),
        ),
        (SPU_WR_EVENT_MASK, DATA, 0),
        (SPU_RD_SIG_NOTIFY_1, COUNT, 0),
        (SPU_RD_SIG_NOTIFY_1, DATA, 0x51),
        (SPU_RD_SIG_NOTIFY_2, COUNT, 0),
        (MFC_CMD, COUNT, 16),
        (MFC_WR_TAG_UPDATE, COUNT, 1),
        (MFC_RD_TAG_STAT, COUNT, 0),
        (MFC_RD_LIST_STALL_STAT, DATA, 0),
        (MFC_RD_ATOMIC_STAT, DATA, 0),
        (SPU_WR_OUT_MBOX, COUNT, 1),
        (SPU_RD_IN_MBOX, COUNT, 0),
        (SPU_WR_OUT_INTR_MBOX, COUNT, 1),
    ];
    for (channel, half, _) in channels {
        program.select_channel(channel);
        program.send_load(None, ld(8, CONTROL, half));
    }

    // Each word that the next SPU program finds.
    let mut code = vec![spu_stqa(3, 0x200)];
    let found = [SPU_RD_EVENT_MASK, MFC_RD_TAG_MASK, SPU_RD_SRR0, SPU_RD_DEC];
    for (at, channel) in (0x210..).step_by(16).zip(found) {
        code.extend([spu_rdch(5, channel), spu_stqa(5, at)]);
    }
    code.push(SPU_STOP);
    program.start_spu(&code);
    program.wait_for_stop();
    for at in (0x200..=0x240).step_by(16) {
        program.send_load(None, lwz(8, LS, at));
    }

    let (words, rt) = program.words();
    let mut expected = vec![0x22, 0];
    expected.extend(registers);
    expected.extend(channels.map(|(.., word)| word));
    // [CBEA p:125 s:9.3.3] the MFC keeps the tag mask until a wrch changes it.
    expected.extend([0x33, 0, 0x155, 0]);
    let (&count, rest) = words.split_last().unwrap();
    assert_eq!(rest, expected, "{words:x?}");
    // The decrementer of the first program runs on.
    // [CBEA p:139 s:9.7] a write to SPU_WrDec loads it and starts it.
    assert!((1..0x7FFF).contains(&count), "{count:#x}");
    let broken = rt.lv2_host().observability().first_invariant_break_line();
    assert_eq!(broken, None);
}

#[test]
fn a_take_back_stops_an_spu_that_runs_or_waits_and_clears_its_next_pc() {
    let waits = [
        spu_send(SPU_WR_OUT_INTR_MBOX, 0x22),
        spu_send(SPU_WR_OUT_INTR_MBOX, 0x33),
    ];
    for code in [vec![SPU_LOOP], waits.concat()] {
        let mut program = Program::new();
        program.start_spu(&code);
        program.replace_spe();
        program.wait_for_stop();
        program.send_load(None, lwz(8, PROBLEM, NPC));
        program.send_load(None, lwz(8, PROBLEM, MBOX_STAT));
        let (words, rt) = program.words();
        assert_eq!(words, [0, 0x400], "{code:x?}: {words:x?}");
        let broken = rt.lv2_host().observability().first_invariant_break_line();
        assert_eq!(broken, None, "{code:x?}");
    }
}

#[test]
fn a_reset_of_an_unread_stall_status_gives_the_data_0_and_stops_a_load_of_its_count() {
    let mut program = acknowledges_an_unread_stall();
    program.replace_spe();
    program.select_channel(MFC_RD_LIST_STALL_STAT);
    program.send_load(None, ld(8, CONTROL, DATA));
    let at = program.last(ld(8, CONTROL, COUNT));
    let unknown = SpeAreaCause::Refused(SpuAreaRefusal::UnknownBits(u64::MAX));
    let expected = stop(unknown, at, 0x6_4068, None);

    let (mut rt, threads) = program.start();
    let run = run_started_kernel(&mut rt, "4.93", threads);
    assert_eq!(run.stop, expected);
    // Facts: `hw.spu.area_reset.channel_data`.
    let data = run.console.as_chunks::<8>().0.last();
    assert_eq!(data, Some(&[0; 8]), "the data of the stall status");
    let broken = rt.lv2_host().observability().first_invariant_break_line();
    assert_eq!(broken, None);
}
