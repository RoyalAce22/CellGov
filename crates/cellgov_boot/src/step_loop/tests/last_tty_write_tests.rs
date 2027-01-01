//! The step loop gives the sink the text of a `sys_tty_write` whose own
//! commit also ends the run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use cellgov_compare::BootOutcome;
use cellgov_core::Runtime;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::spu::{MFC_CMD, MFC_PUT, MFC_SIZE, SPU_RD_IN_MBOX};
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

use crate::manifest::CheckpointTrigger;
use crate::step_loop::{step_loop, PcRing, StepLoopCtx};
use crate::{BootSink, ChildInitPlans, GuestStream};

const TEXT_ADDR: u64 = 0x80;
const TEXT: &[u8] = b"cgov";

/// Writes the buffer of [`TEXT`] to channel 0, over and over. Each step
/// ends at the `sc`. Each call stores its count over the buffer.
const WRITE_LOOP: [u32; 7] = [
    0x3860_0000, // li r3, 0
    0x3880_0080, // li r4, TEXT_ADDR
    0x38A0_0004, // li r5, 4
    0x38C0_0080, // li r6, TEXT_ADDR
    0x3960_0193, // li r11, 403
    0x4400_0002, // sc
    0x4BFF_FFE8, // b -24
];

/// The size of a put that the MFC refuses.
const REFUSED_SIZE: u32 = 3;

/// Queues a put of [`REFUSED_SIZE`] bytes, then parks on the empty
/// inbound mailbox, so the queue reaches the put in a PPU step's commit.
const REFUSED_PUT: [u32; 3] = [
    // wrch MFC_Size, r2
    (0x10D << 21) | ((MFC_SIZE as u32) << 7) | 2,
    // wrch MFC_Cmd, r3
    (0x10D << 21) | ((MFC_CMD as u32) << 7) | 3,
    // rdch r4, SPU_RdInMbox
    (0x00D << 21) | ((SPU_RD_IN_MBOX as u32) << 7) | 4,
];

/// The loop's notes, and the guest's text with the streams joined.
#[derive(Default)]
struct Narration {
    notes: RefCell<Vec<String>>,
    text: RefCell<Vec<u8>>,
}

impl BootSink for Narration {
    fn record(&self, stream: crate::Stream, record: &cellgov_diag::Record) {
        if stream == crate::Stream::Notes {
            let line = cellgov_log::message(&record.event);
            self.notes.borrow_mut().push(line);
        }
    }
    fn guest_text(&self, _stream: GuestStream, bytes: &[u8]) {
        self.text.borrow_mut().extend_from_slice(bytes);
    }
}

/// The SPU is unit 0, so it runs first and queues the put before the
/// first write. The PPU is unit 1.
pub(super) fn runtime() -> Runtime {
    let mut mem = GuestMemory::new(0x1000);
    for (word, addr) in WRITE_LOOP.iter().zip((0u64..).step_by(4)) {
        let range = ByteRange::new(GuestAddr::new(addr), 4).expect("range");
        mem.apply_commit(range, &word.to_be_bytes())
            .expect("mapped");
    }
    let text = ByteRange::new(GuestAddr::new(TEXT_ADDR), TEXT.len() as u64).expect("range");
    mem.apply_commit(text, TEXT).expect("mapped");
    let mut rt = Runtime::new(mem, Budget::new(100), 1_000);
    rt.register_unit_with(|id| {
        let mut spu = SpuExecutionUnit::new(id);
        let state = spu.state_mut();
        for (i, word) in REFUSED_PUT.iter().enumerate() {
            state.ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        state.set_reg_word_splat(2, REFUSED_SIZE);
        state.set_reg_word_splat(3, MFC_PUT);
        spu
    });
    rt.register_unit_with(PpuExecutionUnit::new);
    rt
}

#[test]
fn a_write_whose_commit_raises_an_mfc_exception_still_reaches_the_sink() {
    let mut rt = runtime();
    let narration = Rc::new(Narration::default());
    let sink: Rc<dyn BootSink> = narration.clone();
    let child_init = ChildInitPlans::default();
    let mut steps = 0;
    let mut hle_calls = BTreeMap::new();
    let mut insn_coverage = BTreeMap::new();
    let mut pc_hits = BTreeMap::new();
    let mut timing = None;
    let mut ctx = StepLoopCtx {
        steps: &mut steps,
        hle_calls: &mut hle_calls,
        insn_coverage: &mut insn_coverage,
        trace: true,
        timing: &mut timing,
        loop_start: Instant::now(),
        pc_ring: PcRing::new(),
        last_tty: None,
        last_exit: None,
        pc_hits: &mut pc_hits,
        checkpoint: CheckpointTrigger::ProcessExit,
        tty_oob_count: 0,
        bogus_fd_count: 0,
        dump_mem_fault_ranges: &[],
        obs_null_sink: false,
        child_init: &child_init,
        progress: &(),
        sink,
    };
    let end = step_loop(&mut rt, &mut ctx).expect("the loop runs");
    assert_eq!(end.outcome, BootOutcome::Fault);
    assert_eq!(end.event.name, "mfc_exception");
    let text = cellgov_log::message(&end.event);
    assert!(
        text.starts_with("outcome: SPU_MFC_EXCEPTION at step "),
        "{text}"
    );
    let notes = narration.notes.borrow();
    assert_eq!(
        notes.last().map(String::as_str),
        Some("       -> LV2 tty_write (4 bytes)"),
        "the last step must be a write"
    );
    let taken = &rt.lv2_host().observability().tty_log;
    assert!(taken.starts_with(TEXT), "LV2 took the write");
    assert_eq!(&*narration.text.borrow(), taken);
}
