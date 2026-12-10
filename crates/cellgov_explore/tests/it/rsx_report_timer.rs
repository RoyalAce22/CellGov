//! Whether a label the RSX FIFO advance pass lands reaches the
//! footprint as a clock read.
//!
//! `NV4097_GET_REPORT` writes the guest time of the commit that runs
//! the FIFO advance pass into the report record's timer. A step that
//! puts such a report reads the clock as surely as `mftb` does: a
//! step of another unit that spends ticks first moves the value the
//! timer holds. So the putting step must conflict with any step,
//! however little that step touches. A semaphore release carries the
//! value from its FIFO argument, which no tick moves, so its label is a
//! write and not a clock read.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_explore::dependency::StepFootprint;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::rsx::{
    NV406E_SEMAPHORE_OFFSET, NV406E_SEMAPHORE_RELEASE, NV4097_GET_REPORT, NV_COUNT_SHIFT,
};
use cellgov_ps3_abi::lv2::rsx::control_register::PUT_OFFSET;
use cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET;
use cellgov_time::{Budget, GuestTicks};

const WINDOW: u32 = 0x6010_0000;
const LABEL_BASE: u32 = 0x4000;
const FIFO_BASE: u32 = 0x200;
const RECORD: u32 = 0x30;
const SEMAPHORE: u32 = 0x10;

/// The header word of a one-argument NV method.
fn one_arg(method: u16) -> u32 {
    (1u32 << NV_COUNT_SHIFT) | u32::from(method)
}

/// Puts its FIFO words on its first step, then finishes.
#[derive(Clone)]
struct FifoPutter {
    id: UnitId,
    fifo: Vec<u32>,
    steps: std::cell::Cell<u64>,
}

impl cellgov_exec::ExecutionUnit for FifoPutter {
    type Snapshot = u64;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> cellgov_exec::UnitStatus {
        if self.steps.get() >= 1 {
            cellgov_exec::UnitStatus::Finished
        } else {
            cellgov_exec::UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &cellgov_exec::ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> cellgov_exec::ExecutionStepResult {
        self.steps.set(1);
        let bytes: Vec<u8> = self.fifo.iter().flat_map(|w| w.to_be_bytes()).collect();
        let len = bytes.len() as u64;
        effects.push(Effect::shared_write(
            ByteRange::new(GuestAddr::new(u64::from(FIFO_BASE)), len).unwrap(),
            WritePayload::new(bytes),
            self.id,
            GuestTicks::ZERO,
        ));
        effects.push(Effect::shared_write(
            ByteRange::new(GuestAddr::new(u64::from(WINDOW + PUT_OFFSET)), 4).unwrap(),
            WritePayload::from_slice(&(FIFO_BASE + len as u32).to_be_bytes()),
            self.id,
            GuestTicks::ZERO,
        ));
        cellgov_exec::ExecutionStepResult::spent(cellgov_exec::YieldReason::Finished, budget)
    }

    fn snapshot(&self) -> u64 {
        self.steps.get()
    }
}

/// A runtime whose FIFO consumer reads the flat region through an
/// identity iomap, with the label area at `label_base` (zero leaves it
/// unset, the absolute-offset regime), and one unit that puts `fifo`.
fn rsx_workload(label_base: u32, fifo: Vec<u32>) -> Runtime {
    let regions = vec![
        Region::new(0, 0x10000, "flat", PageSize::Page4K),
        Region::new(u64::from(WINDOW), 0x1000, "rsx_control", PageSize::Page64K),
    ];
    let mem = GuestMemory::from_regions(regions).unwrap();
    let mut rt = Runtime::new(mem, Budget::new(4), 100);
    if label_base != 0 {
        rt.set_rsx_label_base(GuestAddr::new(u64::from(label_base)));
    }
    rt.lv2_host_mut().seed_rsx_window(WINDOW);
    rt.lv2_host_mut().seed_rsx_iomap(0, 0, 0x10000);
    rt.set_rsx_mirror_writes(true);
    rt.register_unit_with(|id| FifoPutter {
        id,
        fifo,
        steps: std::cell::Cell::new(0),
    });
    rt
}

#[test]
fn a_label_the_advance_pass_lands_reads_the_clock_only_when_it_holds_a_timer() {
    // (case, label base, FIFO words, guest address of the checked word,
    // whether the step reads the clock), sorted by case.
    let rows: [(&str, u32, Vec<u32>, u32, bool); 3] = [
        (
            "report timer, absolute offset",
            0,
            vec![one_arg(NV4097_GET_REPORT), RECORD],
            RECORD,
            true,
        ),
        (
            "report timer, under a label base",
            LABEL_BASE,
            vec![one_arg(NV4097_GET_REPORT), RECORD],
            LABEL_BASE + REPORTS_REPORT_OFFSET + RECORD + 4,
            true,
        ),
        (
            "semaphore release, under a label base",
            LABEL_BASE,
            vec![
                one_arg(NV406E_SEMAPHORE_OFFSET),
                SEMAPHORE,
                one_arg(NV406E_SEMAPHORE_RELEASE),
                0x1234,
            ],
            LABEL_BASE + SEMAPHORE,
            false,
        ),
    ];
    for (case, label_base, fifo, word, reads_clock) in rows {
        let put = FIFO_BASE + 4 * fifo.len() as u32;
        let mut rt = rsx_workload(label_base, fifo);
        let mut step = rt.step().unwrap();
        rt.commit_step(&mut step).unwrap();
        assert_eq!(rt.rsx_cursor().get(), put, "{case}: the pass ran the FIFO");

        let mut footprint = StepFootprint::default();
        footprint.note_host_writes(&rt);
        assert!(
            footprint
                .shared_writes
                .iter()
                .any(|r| r.start().raw() == u64::from(word)),
            "{case}: the label word reaches the footprint: {:?}",
            footprint.shared_writes,
        );
        assert_eq!(
            footprint.reads_clock, reads_clock,
            "{case}: only a report timer holds the commit's tick"
        );
        assert_eq!(
            footprint.conflicts(&StepFootprint::default()),
            reads_clock,
            "{case}: a step that touches nothing decides the label only when it is a timer",
        );
    }
}
