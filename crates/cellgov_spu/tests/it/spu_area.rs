//! The SPU unit behind a physical SPU's area gets the committed stores of
//! another unit, and the runtime names the accesses it does not answer.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use std::cell::Cell;

use cellgov_core::{
    LowestClockScheduler, Runtime, SpuAreaBases, SpuAreaError, SpuAreaRefusal, SPU_AREA_LABEL,
    SPU_AREA_WINDOWS, SPU_PRIVILEGE_1_LABEL, SPU_PRIVILEGE_1_WINDOWS,
};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
use cellgov_spu::state::SignalNotifyMode;
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::{Budget, GuestTicks};

pub(crate) const AREA: u64 = 0x200_0030_0000;
pub(crate) const PROBLEM: u64 = AREA + 0x4_0000;
pub(crate) const CONFIG: u64 = AREA + 0x6_4078;
const PRIVILEGE_1: u64 = 0x200_0040_C000;

/// A unit that emits one effect in each step.
#[derive(Clone)]
struct Accessor {
    id: UnitId,
    effects: Vec<Effect>,
    steps: Cell<usize>,
}

impl ExecutionUnit for Accessor {
    type Snapshot = usize;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.steps.get() < self.effects.len() {
            UnitStatus::Runnable
        } else {
            UnitStatus::Finished
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        effects.push(self.effects[self.steps.get()].clone());
        self.steps.set(self.steps.get() + 1);
        ExecutionStepResult {
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            ..ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
        }
    }

    fn snapshot(&self) -> usize {
        self.steps.get()
    }
}

pub(crate) fn range(at: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), len).unwrap()
}

pub(crate) fn store(at: u64, bytes: &[u8]) -> Effect {
    Effect::shared_write(
        range(at, bytes.len() as u64),
        WritePayload::from_slice(bytes),
        UnitId::new(0),
        GuestTicks::ZERO,
    )
}

pub(crate) fn word(at: u64, value: u32) -> Effect {
    store(at, &value.to_be_bytes())
}

/// A runtime whose unit 0 emits `effects`, with a new SPU behind the area
/// of the physical SPU 0.
pub(crate) fn runtime(effects: Vec<Effect>) -> (Runtime, UnitId) {
    let reserved = |base: u64, len: u64, label| {
        let access = RegionAccess::ReservedStrict;
        Region::with_access(base, len as usize, label, PageSize::Page4K, access)
    };
    let mut regions = SPU_AREA_WINDOWS
        .map(|(offset, len)| reserved(AREA + offset, len, SPU_AREA_LABEL))
        .to_vec();
    regions.extend(
        SPU_PRIVILEGE_1_WINDOWS
            .map(|(offset, len)| reserved(PRIVILEGE_1 + offset, len, SPU_PRIVILEGE_1_LABEL)),
    );
    let memory = GuestMemory::from_regions(regions).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(1), 100);
    rt.register_unit_with(|id| Accessor {
        id,
        effects,
        steps: Cell::new(0),
    });
    let spu = rt.register_unit_with(SpuExecutionUnit::new);
    rt.open_spu_area(0, at(AREA), spu).unwrap();
    (rt, spu)
}

fn at(area: u64) -> SpuAreaBases {
    SpuAreaBases {
        area,
        privilege_1: PRIVILEGE_1,
    }
}

/// Commits one step for each of `count` effects, none of them refused.
pub(crate) fn commit(rt: &mut Runtime, count: usize) {
    for _ in 0..count {
        let mut step = rt.step().unwrap();
        assert_eq!(rt.refused_spu_area_access(&step), None);
        rt.commit_step(&mut step).unwrap();
    }
}

pub(crate) fn state(rt: &Runtime, spu: UnitId) -> &cellgov_spu::state::SpuState {
    let unit = rt.registry().get(spu).unwrap().as_any();
    unit.downcast_ref::<SpuExecutionUnit>().unwrap().state()
}

#[test]
fn the_unit_gets_the_local_store_the_signals_and_their_modes() {
    let effects = vec![
        store(AREA + 0x3_FFFD, &[1, 2, 3]),
        word(PROBLEM + 0x1_400C, 0x10),
        // SPU_Cfg S2: logical OR for signal notification 2 alone.
        store(CONFIG, &2u64.to_be_bytes()),
        word(PROBLEM + 0x1_400C, 0x20),
        word(PROBLEM + 0x1_C00C, 0x40),
        word(PROBLEM + 0x1_C00C, 0x80),
    ];
    let count = effects.len();
    let (mut rt, spu) = runtime(effects);
    commit(&mut rt, count);
    let state = state(&rt, spu);
    assert_eq!(state.ls[0x3_FFFC..], [0, 1, 2, 3]);
    let signals: Vec<_> = state.signals.iter().map(|s| (s.mode, s.word)).collect();
    // [CBEA p:239 s:16.4] A store overwrites the register, or ORs into it.
    assert_eq!(
        signals,
        [
            (SignalNotifyMode::Overwrite, 0x20),
            (SignalNotifyMode::LogicalOr, 0xC0)
        ]
    );
}

#[test]
fn each_access_that_the_model_does_not_answer_is_refused_by_its_own_name() {
    let source = UnitId::new(0);
    let cases = [
        (
            Effect::ReservationAcquire {
                line_addr: AREA,
                source,
            },
            0,
            SpuAreaRefusal::Reservation,
        ),
        (
            Effect::SharedReadIntent {
                range: range(AREA, 8),
                source,
            },
            4,
            SpuAreaRefusal::UnwrittenLocalStore,
        ),
        (
            Effect::ConditionalStore {
                range: range(AREA + 8, 4),
                bytes: WritePayload::from_slice(&[0; 4]),
                source,
                source_time: GuestTicks::ZERO,
            },
            8,
            SpuAreaRefusal::Reservation,
        ),
        // SPU_RunCntl: a reserved bit is no run request.
        (
            word(PROBLEM + 0x401C, 4),
            0x4_401C,
            SpuAreaRefusal::StoreBits(4),
        ),
        (
            word(PROBLEM + 0x401C, 5),
            0x4_401C,
            SpuAreaRefusal::RunRequest(5),
        ),
    ];
    for (access, offset, refusal) in cases {
        let (mut rt, _) = runtime(vec![word(AREA, 7), access.clone()]);
        commit(&mut rt, 1);
        let step = rt.step().unwrap();
        let refused = rt.refused_spu_area_access(&step).expect("a refusal");
        assert_eq!(
            (refused.spu, refused.offset, refused.refusal, refused.pc),
            (0, offset, refusal, Some(0x1000)),
            "{access:?}"
        );
    }
}

#[test]
fn a_restore_takes_back_the_written_bytes() {
    let load = Effect::SharedReadIntent {
        range: range(AREA, 4),
        source: UnitId::new(0),
    };
    let (mut rt, _) = runtime(vec![word(AREA, 7), load]);
    let start = rt.snapshot();
    let hash = rt.sync_state_hash();
    commit(&mut rt, 2);
    assert_ne!(rt.sync_state_hash(), hash);
    rt.restore_into(&start);
    rt.set_scheduler(LowestClockScheduler::new());
    assert_eq!(rt.sync_state_hash(), hash);
}

#[test]
fn a_second_area_for_a_physical_spu_is_refused() {
    let (mut rt, _) = runtime(Vec::new());
    let other = rt.register_unit_with(SpuExecutionUnit::new);
    let refusal = rt.open_spu_area(0, at(AREA + 0x8_0000), other);
    assert!(
        matches!(refusal, Err(SpuAreaError::Opened { spu: 0 })),
        "{refusal:?}"
    );
}
