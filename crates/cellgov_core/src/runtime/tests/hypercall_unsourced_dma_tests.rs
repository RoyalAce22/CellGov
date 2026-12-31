//! An unsourced write of a hypercall answer over the main storage that a
//! transfer of a physical SPU reads.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_event::UnitId;
use cellgov_exec::{MfcAccess, MfcPage, MfcRefusal};
use cellgov_lv1::{HypercallAnswer, UnsourcedWrite};
use cellgov_mem::{ByteRange, GuestAddr, PageSize, RegionAccess, UnsourcedOrigin};
use cellgov_ps3_abi::lv1::call::GET_SPE_INTERRUPT_STATUS;
use cellgov_time::GuestTicks;

use super::super::spu_privilege_1::tests::{runtime_with_spe, SPU};
use super::hypercall_dma_window_tests::{request, Idle};
use crate::runtime::spu_commands::{RefusedSpuMfc, SpuMfcStop};
use crate::runtime::{Runtime, StepError};

const MARKED: u64 = 0x1010;
const WHAT: &str = "a copy of a register";

fn range(at: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), len).unwrap()
}

/// A runtime with 16 KB of main storage from 0, where the MFC of [`SPU`]
/// translates each address to itself. Returns the runtime, the unit of the
/// SPU and the unit that makes the hypercall.
fn main_storage() -> (Runtime, UnitId, UnitId) {
    let mut rt = runtime_with_spe(40);
    let (size, access) = (PageSize::Page4K, RegionAccess::ReadWrite);
    rt.memory
        .install_region_with_access(0, 0x4000, "main", size, access)
        .unwrap();
    let caller = rt.register_unit_with(|id| Idle { id });
    let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
    area.translate = |_, _, _, _| {
        Ok(MfcPage {
            ea: 0,
            ra: 0,
            len: 0x4000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    let spu = area.unit;
    (rt, spu, caller)
}

/// Applies an answer to hypercall 67 that leaves the 8 bytes at [`MARKED`]
/// with no known value.
fn mark(rt: &mut Runtime, caller: UnitId) {
    let mut call = request(caller);
    call.number = GET_SPE_INTERRUPT_STATUS;
    let mut answer = HypercallAnswer::success([]);
    answer.unsourced.push(UnsourcedWrite {
        range: range(MARKED, 8),
        what: WHAT,
    });
    rt.apply_hypercall_answer(&call, answer);
}

#[test]
fn an_unsourced_write_over_the_source_of_a_queued_transfer_stops_the_run_at_the_first_such_byte() {
    // Each row: the direction, the address and length in main storage, and the
    // byte that the stop names.
    let rows = [
        (DmaDirection::Get, MARKED, 8, Some(MARKED)),
        (DmaDirection::Get, 0x1000, 0x80, Some(MARKED)),
        (DmaDirection::Get, MARKED + 4, 4, Some(MARKED + 4)),
        (DmaDirection::Get, MARKED - 8, 8, None),
        (DmaDirection::Get, MARKED + 8, 8, None),
        (DmaDirection::Put, MARKED, 8, None),
    ];
    for (direction, at, len, first) in rows {
        let (mut rt, spu, caller) = main_storage();
        let (main, local) = (range(at, len), range(0, len));
        let transfer = match direction {
            DmaDirection::Get => DmaRequest::new(direction, main, local, spu),
            DmaDirection::Put => DmaRequest::new(direction, local, main, spu),
        };
        let done = DmaCompletion::new(transfer.unwrap(), GuestTicks::new(100));
        let payload = (direction == DmaDirection::Put).then(|| vec![0x22; len as usize]);
        rt.dma_queue.enqueue(done, payload);
        mark(&mut rt, caller);
        let origin = UnsourcedOrigin {
            hypercall: 67,
            what: WHAT,
        };
        let stop = first.map(|real| RefusedSpuMfc {
            spu: SPU,
            stop: SpuMfcStop::UnsourcedMainStorage { real, origin },
        });
        assert_eq!(rt.refused_spu_mfc(), stop, "{direction:?} {at:#x}+{len}");
        let refusal = first.map(|_| StepError::SpuMfcRefused);
        assert_eq!(
            rt.landed_refusal(),
            refusal,
            "{direction:?} {at:#x}+{len:#x}"
        );
        if let Some(stop) = stop.filter(|_| at == MARKED) {
            assert_eq!(
                stop.to_string(),
                "the MFC of physical SPU 3: hypercall 67 left a copy of a register at real \
                 0x0000000000001010, which a queued command reads"
            );
        }
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "only a unit behind an SPU area queues one")]
fn an_unsourced_write_over_the_source_of_a_unit_behind_no_area_panics_in_debug() {
    let (mut rt, _, caller) = main_storage();
    let get = DmaRequest::new(DmaDirection::Get, range(MARKED, 8), range(0, 8), caller);
    let done = DmaCompletion::new(get.unwrap(), GuestTicks::new(100));
    rt.dma_queue.enqueue(done, None);
    mark(&mut rt, caller);
}

#[test]
fn a_command_after_an_unsourced_write_gets_a_refusal_by_name_and_no_mfc_fault() {
    let (mut rt, _, caller) = main_storage();
    mark(&mut rt, caller);
    let refused = MfcRefusal::Unmodelled("the memory does not give the bytes at its real address");
    let rows = [
        (MARKED - 8, 8, Ok(vec![range(MARKED - 8, 8)])),
        (MARKED - 8, 0x10, Err(refused)),
        (MARKED, 8, Err(refused)),
        (MARKED + 7, 1, Err(refused)),
        (MARKED + 8, 8, Ok(vec![range(MARKED + 8, 8)])),
    ];
    for (ea, len, expected) in rows {
        let main = rt
            .spu_storage_view()
            .main_storage_pages(SPU, ea, len, MfcAccess::Get)
            .map(|pages| pages.into_iter().map(|page| page.range).collect());
        assert_eq!(main, expected, "{ea:#x}+{len:#x}");
    }
    assert_eq!(rt.landed_refusal(), None);
}
