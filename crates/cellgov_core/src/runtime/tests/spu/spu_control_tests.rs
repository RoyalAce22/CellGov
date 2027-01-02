//! The multisource synchronization status and the storage limit of an SPU
//! whose MFC holds commands.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit, StopRegisters, UnitStatus,
};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::SPU_LSLR_FULL;
use cellgov_time::{Budget, GuestTicks};

use super::super::spu_area::{word_of, SPU_AREA_WINDOWS};
use super::super::spu_privilege_1::tests::{runtime, AT, SPU};
use super::super::spu_proxy::ProxySequence;
use super::*;

/// A stopped unit with a storage limit.
#[derive(Clone)]
struct Limited {
    unit: FakeIsaUnit,
    limit: u32,
    /// An MFC list waits with no element in the runtime's queue.
    holds_list: bool,
}

/// Puts a [`Limited`] unit behind the area of [`SPU`].
fn limit(rt: &mut Runtime, limit: u32, holds_list: bool) -> UnitId {
    let unit = rt.register_unit_with(|id| Limited {
        unit: FakeIsaUnit::new(id, vec![]),
        limit,
        holds_list,
    });
    rt.spu_areas.0.get_mut(&SPU).unwrap().unit = unit;
    unit
}

impl ExecutionUnit for Limited {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.unit.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Finished
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.unit.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn stop_registers(&self) -> Option<StopRegisters> {
        Some(StopRegisters { status: 0, npc: 0 })
    }

    fn local_storage_limit(&self) -> Option<u32> {
        Some(self.limit)
    }

    fn holds_list(&self) -> bool {
        self.holds_list
    }
}

/// Queues a get of no bytes to the local store of `unit` that lands at
/// `time`.
fn queue(rt: &mut Runtime, unit: UnitId, time: u64) {
    let nothing = ByteRange::new(GuestAddr::new(0), 0).unwrap();
    let get = DmaRequest::new(DmaDirection::Get, nothing, nothing, unit).unwrap();
    rt.dma_queue
        .enqueue(DmaCompletion::new(get, GuestTicks::new(time)), None);
}

/// The word that the window of `MFC_MSSync` shows, which is the first one
/// after the local store.
fn shown_sync(rt: &Runtime) -> u64 {
    let (offset, len) = SPU_AREA_WINDOWS[1];
    let window = ByteRange::new(GuestAddr::new(AT.area + offset), len).unwrap();
    word_of(&rt.memory.read(window).unwrap())
}

/// [CBEA p:105 s:8.8.1] S is 1 until all transfers received before the store are complete.
/// [CBE-Handbook p:360 s:12.5] a context save polls MFC_MSSync for 0 while a suspended queue still holds commands.
#[test]
fn a_synchronization_waits_for_the_transfers_before_the_store_and_for_no_other() {
    let mut rt = runtime();
    let unit = limit(&mut rt, SPU_LSLR_FULL, true);
    let request = |rt: &mut Runtime| {
        rt.land_spu_control_store(SPU, ControlRegister::MultisourceSync, 1)
            .unwrap();
        rt.project_spu_area(SPU);
        shown_sync(rt)
    };
    assert!(!rt.mfc_queue_empty(&rt.spu_areas.0[&SPU]));
    assert_eq!(request(&mut rt), 0, "a list with no transfer in progress");
    queue(&mut rt, unit, 10);
    // The window shows the status of its last projection.
    rt.project_spu_area(SPU);
    assert_eq!(shown_sync(&rt), 0, "a transfer after the store");
    assert_eq!(request(&mut rt), 1, "a queued transfer");
    queue(&mut rt, unit, 20);
    rt.time = GuestTicks::new(10);
    assert_eq!(rt.fire_dma_completions().len(), 1);
    assert_eq!(shown_sync(&rt), 0, "the later transfer is still queued");
}

#[test]
fn the_limit_holds_while_the_mfc_has_a_command_and_bounds_a_proxy_command() {
    let mut rt = runtime();
    let unit = limit(&mut rt, 0xFFF, false);
    let check = |rt: &Runtime, value| {
        let area = &rt.spu_areas.0[&SPU];
        rt.check_spu_control_store(area, ControlRegister::StorageLimit, value)
    };
    let full = u64::from(SPU_LSLR_FULL);
    assert_eq!(check(&rt, full), Ok(()));
    // The limit is a word, so the store refuses each bit above it.
    let high = 1 << 32;
    let refused = Err(SpuAreaRefusal::StoreBits(high));
    assert_eq!(check(&rt, high | full), refused);

    // A command that ends at the limit gets as far as its translation.
    let proxy = |rt: &Runtime, lsa| {
        let mut area = rt.spu_areas.0[&SPU].clone();
        area.proxy.sequence = ProxySequence::Command {
            lsa,
            ea: 0,
            command: 0x100 << 48 | 0x40,
        };
        rt.next_spu_proxy_transfer(SPU, &area).unwrap_err()
    };
    let past = SpuAreaRefusal::ProxyUnmodelled("it runs past the end of the local store");
    assert_eq!(proxy(&rt, 0xF80), past);
    assert!(matches!(
        proxy(&rt, 0xF00),
        SpuAreaRefusal::ProxyTranslation(_)
    ));

    queue(&mut rt, unit, 10);
    assert_eq!(check(&rt, full), Err(SpuAreaRefusal::StorageLimitInUse));
}
