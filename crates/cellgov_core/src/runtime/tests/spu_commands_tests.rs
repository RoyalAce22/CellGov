//! What the runtime keeps of the MFC commands that an SPU issues: the
//! effective address of the last one, and the first stop.

use cellgov_effects::Effect;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit, MfcPage, UnitStatus,
};
use cellgov_mem::{PageSize, RegionAccess};
use cellgov_time::Budget;

use super::super::spu_privilege_1::tests::{runtime, runtime_with_spe, SPU};
use super::super::spu_proxy::ProxySequence;
use super::*;

/// A unit whose last step translated an address for its MFC.
#[derive(Clone)]
struct Translated {
    unit: FakeIsaUnit,
    address: Option<u64>,
}

impl ExecutionUnit for Translated {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.unit.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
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

    fn take_mfc_address(&mut self) -> Option<u64> {
        self.address.take()
    }
}

#[test]
fn mfc_dar_keeps_the_address_of_the_last_command_of_either_queue() {
    // MFC_DAR before the step, the address of the step, and MFC_DAR after.
    let rows = [
        (None, None, None),
        (None, Some(0x80), Some(0x80)),
        (Some(0x100), Some(0x80), Some(0x80)),
        // A step with no command leaves the address of a proxy command.
        (Some(0x100), None, Some(0x100)),
    ];
    for (before, address, after) in rows {
        let mut rt = runtime();
        let unit = rt.register_unit_with(|id| Translated {
            unit: FakeIsaUnit::new(id, vec![]),
            address,
        });
        let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
        area.unit = unit;
        area.mfc_dar = before;
        rt.follow_spu_areas(unit, false);
        assert_eq!(rt.spu_areas.0[&SPU].mfc_dar, after, "{address:?}");
    }

    // A queued proxy command replaces the address too.
    let mut rt = runtime_with_spe(40);
    let (size, access) = (PageSize::Page4K, RegionAccess::ReadWrite);
    rt.memory
        .install_region_with_access(0, 0x1000, "main", size, access)
        .unwrap();
    let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
    area.translate = |_, _, _, _| {
        Ok(MfcPage {
            ea: 0,
            ra: 0,
            len: 0x1000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    area.mfc_dar = Some(0x100);
    area.proxy.sequence = ProxySequence::Command {
        lsa: 0,
        ea: 0x80,
        command: 16 << 48 | 0x40,
    };
    rt.queue_spu_proxy_command(SPU);
    assert_eq!(rt.spu_areas.0[&SPU].mfc_dar, Some(0x80), "proxy command");
}

#[test]
fn the_first_stop_stays_and_a_restore_takes_it_back() {
    let mut rt = runtime();
    let free = rt.snapshot();
    let first = SpuMfcStop::TakenBack;
    rt.refuse_spu_mfc(SPU, first);
    rt.refuse_spu_mfc(SPU + 1, SpuMfcStop::TakenBack);
    let stop = RefusedSpuMfc {
        spu: SPU,
        stop: first,
    };
    assert_eq!(rt.refused_spu_mfc(), Some(stop));
    assert_eq!(rt.landed_refusal(), Some(StepError::SpuMfcRefused));
    let stopped = rt.snapshot();
    rt.restore_into(&free);
    assert_eq!(rt.landed_refusal(), None);
    rt.restore_into(&stopped);
    assert_eq!(rt.refused_spu_mfc(), Some(stop));
}
