//! Replays `lv1_sc_unit_events` on a thread without supervisor registers.
//! The 4.93 capture supplies the FP and VXU unit bits around each event that can clear them.

use cellgov_exec::{ExecutionContext, ExecutionUnit, ResumeKind, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_supervisor::GAME_THREAD_MSR;
use cellgov_time::Budget;

const PROBE: &str = "lv1_sc_unit_events";

/// The case count of the probe.
const CASES: usize = 18;
/// The doublewords ahead of the first case, and those of one case.
const HEADER_WORDS: usize = 8;
const CASE_WORDS: usize = 12;

/// The time base ticks for which the preempting threads hold both hardware
/// threads: 5 ms.
const PREEMPTED_TICKS: u64 = 399_000;

/// The address of the operand that `lfd` and `lvx` load.
const OPERAND: u64 = 0x800;

/// `nop`.
const NOP: u32 = 0x6000_0000;
/// `sc`.
const SC: u32 = 0x4400_0002;

/// The instructions of the probe's USE `use_kind`.
fn use_words(use_kind: u64) -> &'static [u32] {
    match use_kind {
        0 => &[],
        1 => &[0xFC21_082A],              // fadd f1,f1,f1
        2 => &[0x1021_0800],              // vaddubm v1,v1,v1
        3 => &[0xFC21_082A, 0x1021_0800], // both
        4 => &[0xC829_0000],              // lfd f1,0(r9)
        5 => &[0x7C20_48CE],              // lvx v1,0,r9
        6 => &[0x7C09_52AC],              // dst r9,r10,0
        7 => &[0x7C00_066C],              // dss 0
        8 => &[0x7D20_42A6, 0x7D20_43A6], // mfspr r9,256; mtspr 256,r9
        k => panic!("use {k}"),
    }
}

/// Returns how the thread runs again after the probe's EVENT `event`: the
/// return code of a system call, and the resume mark of a switch. The code is
/// 0 for each system call, because no unit bit depends on it.
fn event_outcome(event: u64) -> (Option<u64>, Option<ResumeKind>) {
    match event {
        // No event, and the loop of `sc 1`.
        0 | 3 => (None, None),
        // sys_time_get_timebase_frequency and sys_ppu_thread_yield.
        1 | 2 => (Some(0), None),
        4 => (None, Some(ResumeKind::Preempted)),
        // sys_ppu_thread_join and sys_timer_usleep, which block.
        5 | 6 => (Some(0), Some(ResumeKind::Woken)),
        k => panic!("event {k}"),
    }
}

/// The r12 that an `sc 1` at the unit's pc returns.
fn r12(unit: &PpuExecutionUnit) -> u64 {
    GAME_THREAD_MSR | unit.state().units_used()
}

/// Runs the instructions of `use_kind` and the event `event`, and returns r12
/// before and after the event.
fn replay(use_kind: u64, event: u64) -> [u64; 2] {
    let (code, resumed) = event_outcome(event);
    let used = use_words(use_kind);
    let mut words = used.to_vec();
    if code.is_some() {
        words.push(SC);
    }
    words.push(NOP);

    let mut mem = GuestMemory::new(0x1000);
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let mut unit = PpuExecutionUnit::new(cellgov_event::UnitId::new(0));
    unit.state_mut().set_gpr(9, OPERAND);
    let run = |unit: &mut PpuExecutionUnit, ctx: &ExecutionContext<'_>| {
        unit.run_until_yield(Budget::new(1), ctx, &mut Vec::new())
            .yield_reason
    };

    let plain = ExecutionContext::new(&mem);
    for _ in used {
        assert_eq!(run(&mut unit, &plain), YieldReason::BudgetExhausted);
    }
    let before = r12(&unit);
    let resume = match code {
        Some(code) => {
            assert_eq!(run(&mut unit, &plain), YieldReason::Syscall);
            ExecutionContext::with_syscall_return(&mem, &[], code)
        }
        None => ExecutionContext::new(&mem),
    }
    .with_resumed(resumed);
    assert_eq!(run(&mut unit, &resume), YieldReason::BudgetExhausted);
    [before, r12(&unit)]
}

#[test]
fn each_event_keeps_or_clears_the_unit_bits_of_a_title_thread_as_the_console_does() {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u64> = payload
        .as_chunks::<8>()
        .0
        .iter()
        .map(|&w| u64::from_be_bytes(w))
        .collect();
    assert_eq!(words.len(), HEADER_WORDS + CASES * CASE_WORDS);
    assert_eq!(words[1], CASES as u64, "the cases that ran");
    for (case, w) in words[HEADER_WORDS..]
        .as_chunks::<CASE_WORDS>()
        .0
        .iter()
        .enumerate()
    {
        let (use_kind, event) = (w[0], w[1]);
        assert_eq!(w[7], 0, "case {case}: the helpers' return codes");
        if event == 4 {
            assert!(w[5] >= PREEMPTED_TICKS, "case {case}: gap {}", w[5]);
        }
        if event == 3 {
            assert!(w[5] > 0, "case {case}: an interrupt kept both bits");
            assert_eq!(w[11], 0, "case {case}: losses of one bit alone");
        }
        assert_eq!(
            replay(use_kind, event),
            [w[2], w[4]],
            "case {case}: use {use_kind}, event {event}"
        );
    }
}
