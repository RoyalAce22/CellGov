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
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, MfcAccess, MfcPage,
    MfcTranslationError, MfcTranslationRegisters, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::hw::spu::event;
use cellgov_spu::state::SignalNotifyMode;
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::{Budget, GuestTicks};

pub(crate) const AREA: u64 = 0x200_0030_0000;
pub(crate) const PROBLEM: u64 = AREA + 0x4_0000;
pub(crate) const CONFIG: u64 = AREA + 0x6_4078;
pub(crate) const PRIVILEGE_1: u64 = 0x200_0040_C000;

/// `SPU_Out_Mbox` [CBEA p:98 s:8.6.1].
pub(crate) const OUT_MBOX: u64 = PROBLEM + 0x4004;
/// `SPU_Out_Intr_Mbox` [CBEA p:231 s:15.12].
pub(crate) const OUT_INTR_MBOX: u64 = AREA + 0x6_4000;

/// A unit that emits one effect for each unit of its budget.
#[derive(Clone)]
struct Accessor {
    id: UnitId,
    effects: Vec<Effect>,
    /// The number of effects that it emitted.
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
        let rest = &self.effects[self.steps.get()..];
        let count = rest.len().min(budget.raw() as usize);
        effects.extend_from_slice(&rest[..count]);
        self.steps.set(self.steps.get() + count);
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
    runtime_with(effects, SpuExecutionUnit::new)
}

/// [`runtime`] with the SPU that `spu` gives, and main storage at 0.
pub(crate) fn runtime_with(
    effects: Vec<Effect>,
    spu: impl FnOnce(UnitId) -> SpuExecutionUnit,
) -> (Runtime, UnitId) {
    let (mut rt, spu) = runtime_without_area(effects, spu);
    open(&mut rt, spu);
    (rt, spu)
}

/// Puts `spu` behind the area of the physical SPU 0.
pub(crate) fn open(rt: &mut Runtime, spu: UnitId) {
    rt.open_spu_area(0, at(AREA), spu, no_segment).unwrap();
}

/// [`runtime_with`] before the area of the SPU opens.
pub(crate) fn runtime_without_area(
    effects: Vec<Effect>,
    spu: impl FnOnce(UnitId) -> SpuExecutionUnit,
) -> (Runtime, UnitId) {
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
    regions.push(Region::new(0, 0x1000, "main", PageSize::Page4K));
    let memory = GuestMemory::from_regions(regions).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(1), 200);
    add_accessor(&mut rt, effects);
    let spu = rt.register_unit_with(spu);
    (rt, spu)
}

/// Adds a unit that emits `effects`.
pub(crate) fn add_accessor(rt: &mut Runtime, effects: Vec<Effect>) -> UnitId {
    rt.register_unit_with(|id| Accessor {
        id,
        effects,
        steps: Cell::new(0),
    })
}

/// The translation of an MFC whose SLB holds no entry.
fn no_segment(
    _: &MfcTranslationRegisters,
    _: &GuestMemory,
    ea: u64,
    _: MfcAccess,
) -> Result<MfcPage, MfcTranslationError> {
    Err(MfcTranslationError::Segment { ea })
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
    use SpuAreaRefusal::{ChannelStore, StoreBits, UnmodelledChannel};
    let source = UnitId::new(0);
    // The first four bytes of the local store.
    let seed = || vec![word(AREA, 7)];
    let select = |channel| vec![doubleword(CHANNEL, channel)];
    let store = |channel, value| ChannelStore { channel, value };
    // The setup stores, the refused access, its offset and its refusal,
    // sorted by the offset.
    let cases = [
        (
            seed(),
            Effect::ReservationAcquire {
                line_addr: AREA,
                source,
            },
            0,
            SpuAreaRefusal::Reservation,
        ),
        (
            seed(),
            Effect::SharedReadIntent {
                range: range(AREA, 8),
                source,
            },
            4,
            SpuAreaRefusal::UnwrittenLocalStore,
        ),
        (
            seed(),
            Effect::ConditionalStore {
                range: range(AREA + 8, 4),
                bytes: WritePayload::from_slice(&[0; 4]),
                source,
                source_time: GuestTicks::ZERO,
            },
            8,
            SpuAreaRefusal::Reservation,
        ),
        // [CBEA p:235 s:16.2] SPU_LSLR limits the size of the local store.
        (
            vec![doubleword(AREA + 0x6_4058, 0xFFF)],
            Effect::SharedReadIntent {
                range: range(AREA + 0xFFC, 8),
                source,
            },
            0x1000,
            SpuAreaRefusal::PastStorageLimit,
        ),
        // MFC_MSSync is the word after the local store [CBEA p:105 s:8.8.1].
        (
            seed(),
            doubleword(AREA + 0x3_FFFC, 0),
            0x4_0000,
            SpuAreaRefusal::PartialRegister,
        ),
        (
            seed(),
            doubleword(PROBLEM, 0),
            0x4_0000,
            SpuAreaRefusal::PartialRegister,
        ),
        // The two outbound mailboxes take no store, and hold no message
        // here.
        (
            seed(),
            word(OUT_MBOX, 0),
            0x4_4004,
            SpuAreaRefusal::ReadOnly,
        ),
        (
            seed(),
            Effect::SharedReadIntent {
                range: range(OUT_MBOX, 4),
                source,
            },
            0x4_4004,
            SpuAreaRefusal::EmptyMailbox,
        ),
        // SPU_Mbox_Stat takes no store.
        (
            seed(),
            word(PROBLEM + 0x4014, 0),
            0x4_4014,
            SpuAreaRefusal::ReadOnly,
        ),
        // SPU_RunCntl: a reserved bit is no run request.
        (seed(), word(PROBLEM + 0x401C, 4), 0x4_401C, StoreBits(4)),
        (
            seed(),
            word(PROBLEM + 0x401C, 6),
            0x4_401C,
            SpuAreaRefusal::RunRequest(6),
        ),
        // A doubleword is more than the word of SPU_Status.
        (
            seed(),
            doubleword(PROBLEM + 0x4024, 0),
            0x4_4024,
            SpuAreaRefusal::PartialRegister,
        ),
        (
            seed(),
            doubleword(OUT_INTR_MBOX, 0),
            0x6_4000,
            SpuAreaRefusal::ReadOnly,
        ),
        (
            seed(),
            Effect::SharedReadIntent {
                range: range(OUT_INTR_MBOX, 8),
                source,
            },
            0x6_4000,
            SpuAreaRefusal::EmptyMailbox,
        ),
        // The index takes 5 bits. Channel 0 has the reserved bit 29,
        // channel 27 the reserved bits 0 to 28, and the high word is
        // reserved.
        (vec![], doubleword(CHANNEL, 0x3E), 0x6_4060, StoreBits(0x20)),
        // A count store takes only the count of the empty channel. The mask
        // has no count here.
        (
            select(1),
            doubleword(COUNT, 1),
            0x6_4068,
            UnmodelledChannel(1),
        ),
        (select(3), doubleword(COUNT, 1), 0x6_4068, store(3, 1)),
        (select(21), doubleword(COUNT, 15), 0x6_4068, store(21, 15)),
        (select(0), doubleword(DATA, 0x1FFF), 0x6_4070, StoreBits(4)),
        (
            select(3),
            doubleword(DATA, 1 << 32),
            0x6_4070,
            StoreBits(1 << 32),
        ),
        // Channel 7 has neither a count nor data here.
        (
            select(7),
            doubleword(DATA, 0),
            0x6_4070,
            UnmodelledChannel(7),
        ),
        (select(24), doubleword(DATA, 1), 0x6_4070, store(24, 1)),
        (select(27), doubleword(DATA, 0xF), 0x6_4070, StoreBits(8)),
        // The outbound mailbox channel has no data here.
        (
            select(28),
            doubleword(DATA, 0),
            0x6_4070,
            UnmodelledChannel(28),
        ),
        // The data 0 is taken only while the mailbox is empty.
        (
            vec![word(PROBLEM + 0x400C, 0x77), doubleword(CHANNEL, 29)],
            doubleword(DATA, 0),
            0x6_4070,
            store(29, 0),
        ),
    ];
    for (setup, access, offset, refusal) in cases {
        let count = setup.len();
        let mut effects = setup;
        effects.push(access.clone());
        let (mut rt, _) = runtime(effects);
        commit(&mut rt, count);
        let step = rt.step().unwrap();
        let refused = rt.refused_spu_area_access(&step);
        let refused = refused.unwrap_or_else(|| panic!("{offset:#x}: no refusal of {access:?}"));
        assert_eq!(
            (refused.spu, refused.offset, refused.refusal, refused.pc),
            (0, offset, refusal, Some(0x1000)),
            "{offset:#x}: {access:?}, refusal {refusal:?}"
        );
    }
}

/// Privilege 2 doublewords: the selected channel, its count and its data.
pub(crate) const CHANNEL: u64 = AREA + 0x6_4060;
pub(crate) const COUNT: u64 = AREA + 0x6_4068;
pub(crate) const DATA: u64 = AREA + 0x6_4070;

pub(crate) fn doubleword(at: u64, value: u64) -> Effect {
    store(at, &value.to_be_bytes())
}

/// The refusal of the load that ends `effects`, or the word that it gives.
fn last(effects: Vec<Effect>) -> Result<u64, SpuAreaRefusal> {
    let count = effects.len();
    let Effect::SharedReadIntent { range: window, .. } = effects[count - 1] else {
        panic!("the last effect is a load");
    };
    let (mut rt, _) = runtime(effects);
    commit(&mut rt, count - 1);
    let step = rt.step().unwrap();
    match rt.refused_spu_area_access(&step) {
        Some(refused) => Err(refused.refusal),
        None => Ok(rt
            .memory()
            .read(window)
            .unwrap()
            .iter()
            .fold(0, |word, &byte| word << 8 | u64::from(byte))),
    }
}

#[test]
fn a_channel_load_gives_a_word_only_after_a_source_gave_it() {
    use SpuAreaRefusal::UnknownBits;
    const SIGNAL_1: u64 = PROBLEM + 0x1_400C;
    const SIGNAL_2: u64 = PROBLEM + 0x1_C00C;
    let select = |channel| doubleword(CHANNEL, channel);
    let load = |at| Effect::SharedReadIntent {
        range: range(at, 8),
        source: UnitId::new(0),
    };
    let message = || word(PROBLEM + 0x400C, 0x77);
    let unknown = Err(UnknownBits(u64::MAX));
    let cases = [
        // lv1's reset gives the counts of channels 3 and 21, and the data
        // of channel 25. It gives no count for channel 27 and no data for
        // channel 3.
        // Facts: `hw.spu.area_reset.channel_counts`,
        // `hw.spu.area_reset.channel_data`.
        (vec![select(3), load(COUNT)], Ok(0)),
        (vec![select(21), load(COUNT)], Ok(16)),
        (vec![select(25), load(DATA)], Ok(0)),
        (vec![select(27), load(COUNT)], unknown),
        (vec![select(3), load(DATA)], unknown),
        (vec![select(27), doubleword(COUNT, 0), load(COUNT)], Ok(0)),
        // The count and the data of an unread signal.
        (vec![word(SIGNAL_1, 0x40), select(3), load(COUNT)], Ok(1)),
        (vec![word(SIGNAL_1, 0x40), select(3), load(DATA)], Ok(0x40)),
        // In OR mode, the word keeps bits from before the store.
        (
            vec![
                doubleword(CONFIG, 1),
                word(SIGNAL_1, 0x40),
                select(3),
                load(DATA),
            ],
            unknown,
        ),
        // The inbound mailbox, and the store that empties it.
        (vec![message(), select(29), load(COUNT)], Ok(1)),
        (
            vec![message(), select(29), doubleword(COUNT, 0), load(COUNT)],
            Ok(0),
        ),
        // SPU_Mbox_Stat then counts four free entries.
        (
            vec![
                message(),
                select(29),
                doubleword(COUNT, 0),
                Effect::SharedReadIntent {
                    range: range(PROBLEM + 0x4014, 4),
                    source: UnitId::new(0),
                },
            ],
            Ok(0x400),
        ),
        // A message gives the data, also after a message that a store removed.
        (
            vec![
                message(),
                select(29),
                doubleword(COUNT, 0),
                message(),
                load(DATA),
            ],
            Ok(0x77),
        ),
        (
            vec![select(29), doubleword(DATA, 0), select(29), load(DATA)],
            Ok(0),
        ),
        // With no second store of the index, the load reaches the entry
        // after the one that the store gave.
        (vec![select(29), doubleword(DATA, 0), load(DATA)], unknown),
        // A store after a load gives a later entry than the oldest one.
        (
            vec![
                select(29),
                doubleword(DATA, 0),
                message(),
                select(29),
                load(DATA),
                doubleword(COUNT, 0),
                doubleword(DATA, 0),
                select(29),
                load(DATA),
            ],
            unknown,
        ),
        // A signal raises S1, and the first message raises Mb.
        // [CBEA p:164 s:9.12.9] a count that changes from 0 to 1 sets S1.
        // [CBEA p:160 s:9.12.4] a count that changes from 0 sets Mb.
        (
            vec![
                select(0),
                doubleword(DATA, 0),
                word(SIGNAL_1, 0x40),
                load(DATA),
            ],
            Ok(u64::from(event::S1)),
        ),
        (
            vec![select(0), doubleword(DATA, 0), message(), load(DATA)],
            Ok(u64::from(event::MB)),
        ),
        (
            vec![
                message(),
                select(0),
                doubleword(DATA, 0),
                message(),
                load(DATA),
            ],
            Ok(0),
        ),
        // With the reset's mask of 0, no event changes the count of the
        // event status.
        (vec![select(0), word(SIGNAL_1, 0x40), load(COUNT)], Ok(0)),
        // An event that the mask enables sets that count, also before the
        // first store of the pending events.
        // [CBEA p:147 s:9.11.1] an event whose bit in the mask is 1 sets the count to 1.
        (
            vec![
                select(0),
                doubleword(DATA, 0),
                select(1),
                doubleword(DATA, u64::from(event::MB)),
                message(),
                select(0),
                load(COUNT),
            ],
            Ok(1),
        ),
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::MB)),
                message(),
                select(0),
                load(COUNT),
            ],
            Ok(1),
        ),
        // A mask that enables only another event keeps the count at 0.
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::S1)),
                message(),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        // Each signal sets its own event.
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::S1)),
                word(SIGNAL_1, 0x40),
                select(0),
                load(COUNT),
            ],
            Ok(1),
        ),
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::S2)),
                word(SIGNAL_2, 0x40),
                select(0),
                load(COUNT),
            ],
            Ok(1),
        ),
        // An enabled event that was pending before sets the count, as the
        // `spu_event_repeat` capture shows.
        (
            vec![
                select(0),
                doubleword(DATA, u64::from(event::MB)),
                select(1),
                doubleword(DATA, u64::from(event::MB)),
                message(),
                select(0),
                load(COUNT),
            ],
            Ok(1),
        ),
        // A write to a channel that is not empty changes no count from 0.
        (
            vec![
                message(),
                select(0),
                doubleword(DATA, 0),
                select(1),
                doubleword(DATA, u64::from(event::MB)),
                message(),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        (
            vec![
                word(SIGNAL_1, 0x40),
                select(0),
                doubleword(DATA, 0),
                select(1),
                doubleword(DATA, u64::from(event::S1)),
                word(SIGNAL_1, 0x40),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        // A store that empties a channel raises no event.
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::S1)),
                select(3),
                doubleword(COUNT, 0),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        (
            vec![
                select(0),
                doubleword(DATA, 0),
                select(27),
                doubleword(COUNT, 0),
                select(0),
                load(DATA),
            ],
            Ok(0),
        ),
        // [CBEA p:237 s:16.3.2] a data store does not change the count.
        (
            vec![
                select(0),
                doubleword(DATA, 0),
                select(3),
                doubleword(DATA, 0x40),
                select(0),
                load(DATA),
            ],
            Ok(0),
        ),
        // A count store to an empty status channel leaves its data.
        (vec![select(25), doubleword(COUNT, 0), load(DATA)], Ok(0)),
        // lv1's reset does not give the count of channel 9, so the first
        // store of its count can raise Ms. The second one cannot.
        (
            vec![
                select(0),
                doubleword(DATA, 0),
                select(9),
                doubleword(COUNT, 1),
                select(0),
                load(DATA),
            ],
            unknown,
        ),
        (
            vec![
                select(9),
                doubleword(COUNT, 1),
                select(0),
                doubleword(DATA, 0),
                select(9),
                doubleword(COUNT, 1),
                select(0),
                load(DATA),
            ],
            Ok(0),
        ),
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::MS)),
                select(9),
                doubleword(COUNT, 1),
                select(0),
                load(COUNT),
            ],
            unknown,
        ),
        // A store of the count gives it, also after the possible Ms.
        // [CBEA p:238 s:16.3.3] the register initializes the count of a channel.
        (
            vec![
                select(1),
                doubleword(DATA, u64::from(event::MS)),
                select(9),
                doubleword(COUNT, 1),
                select(0),
                doubleword(COUNT, 0),
                load(COUNT),
            ],
            Ok(0),
        ),
        (
            vec![
                select(9),
                doubleword(COUNT, 1),
                select(0),
                doubleword(DATA, 0),
                select(1),
                doubleword(DATA, u64::from(event::MS)),
                select(9),
                doubleword(COUNT, 1),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        // [CBEA p:145 s:9.11, Figure 9-1] only an event or a wrch raises the count of the event status, so a store that enables a pending event leaves it.
        (
            vec![
                select(0),
                doubleword(DATA, 0x10),
                select(1),
                doubleword(DATA, 0x10),
                select(0),
                load(COUNT),
            ],
            Ok(0),
        ),
        // The mask keeps a reserved bit.
        (vec![select(1), doubleword(DATA, 4), load(DATA)], Ok(4)),
    ];
    for (index, (effects, expected)) in cases.into_iter().enumerate() {
        assert_eq!(last(effects), expected, "case {index}");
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
    let refusal = rt.open_spu_area(0, at(AREA + 0x8_0000), other, no_segment);
    assert!(
        matches!(refusal, Err(SpuAreaError::Opened { spu: 0 })),
        "{refusal:?}"
    );
}
