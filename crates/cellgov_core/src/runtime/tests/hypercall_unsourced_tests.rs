use std::cell::RefCell;
use std::rc::Rc;

use super::hypercall_dma_window_tests::{request, Idle};
use cellgov_effects::{Effect, WritePayload};
use cellgov_lv1::{HypercallAnswer, UnsourcedWrite};
#[cfg(debug_assertions)]
use cellgov_lv1::{PAGE_TABLE_STORAGE_BASE, PAGE_TABLE_STORAGE_BYTES};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, UnsourcedOrigin};
use cellgov_ps3_abi::lv1::call::GET_SPE_INTERRUPT_STATUS;
use cellgov_sync::ReservedLine;
use cellgov_time::Budget;
use cellgov_trace::{HostWriter, TraceReader, TraceRecord};

#[cfg(debug_assertions)]
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::{Runtime, RuntimeTap};

/// The addresses of the writes that the tap gets.
struct Tapped(Rc<RefCell<Vec<u64>>>);

impl RuntimeTap for Tapped {
    fn write(&mut self, _space: u32, addr: u64, _bytes: &[u8]) {
        self.0.borrow_mut().push(addr);
    }
}

fn range(at: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), 8).unwrap()
}

fn unsourced(at: u64) -> UnsourcedWrite {
    UnsourcedWrite {
        range: range(at),
        what: "a copy of a register",
    }
}

#[test]
fn an_unsourced_write_of_an_answer_marks_its_bytes_as_a_hypervisor_write_after_the_known_ones() {
    let mut rt = Runtime::new(GuestMemory::new(0x4000), Budget::new(4), 100);
    let unit = rt.register_unit_with(|id| Idle { id });
    let other = rt.register_unit_with(|id| Idle { id });
    for (holder, line) in [(unit, 0x1000), (other, 0x1000)] {
        rt.reservations_mut()
            .insert_or_replace(holder, ReservedLine::containing(line));
    }
    let mut call = request(unit);
    call.number = GET_SPE_INTERRUPT_STATUS;
    let known = |at| Effect::SharedWriteIntent {
        range: range(at),
        bytes: WritePayload::new(vec![0x22; 8]),
        source: unit,
        source_time: call.tick,
    };
    let mut answer = HypercallAnswer::success([]);
    // A known write and an unsourced one of the same bytes. lv1's enable of a
    // type 0 SPE stores 0 in each register copy before it copies the registers.
    answer.effects.extend([known(0x2000), known(0x2008)]);
    answer
        .unsourced
        .extend([unsourced(0x2008), unsourced(0x1010)]);
    let tapped = Rc::new(RefCell::new(Vec::new()));
    rt.set_tap(Box::new(Tapped(Rc::clone(&tapped))));
    rt.apply_hypercall_answer(&call, answer);

    assert_eq!(*tapped.borrow(), [0x2000, 0x2008]);
    let origin = UnsourcedOrigin {
        hypercall: 67,
        what: "a copy of a register",
    };
    assert_eq!(rt.memory.read(range(0x2000)).unwrap()[..], [0x22; 8]);
    for at in [0x2008, 0x1010] {
        assert_eq!(rt.memory.unsourced_byte(at, 8), Some((at, origin)));
    }
    let cleared: Vec<(HostWriter, u64, u32)> = TraceReader::new(rt.trace().bytes())
        .filter_map(|record| match record.unwrap() {
            TraceRecord::HostWrite {
                writer,
                addr,
                reservations_cleared,
                ..
            } => Some((writer, addr, reservations_cleared)),
            _ => None,
        })
        .collect();
    let expected = [(0x2000, 0), (0x2008, 0), (0x2008, 0), (0x1010, 1)];
    assert_eq!(
        cleared,
        expected.map(|(addr, count)| (HostWriter::Hypervisor, addr, count))
    );
    assert_eq!(rt.reservations().get(other), None);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "hypercall 67 left a copy of a register for UnitId(0), which the space refuses"
)]
fn an_unsourced_write_that_the_space_refuses_panics_in_debug() {
    let mut rt = Runtime::new(GuestMemory::new(0x4000), Budget::new(4), 100);
    let unit = rt.register_unit_with(|id| Idle { id });
    let mut call = request(unit);
    call.number = GET_SPE_INTERRUPT_STATUS;
    let mut answer = HypercallAnswer::success([]);
    answer.unsourced.push(unsourced(0x4000));
    rt.apply_hypercall_answer(&call, answer);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "hypercall 67 left a copy of a register in lv1's page table storage")]
fn an_unsourced_write_into_the_page_table_storage_panics_in_debug() {
    let mut rt = Runtime::new(GuestMemory::new(0x4000), Budget::new(4), 100);
    let unit = rt.register_unit_with(|id| Idle { id });
    let mut call = request(unit);
    call.number = GET_SPE_INTERRUPT_STATUS;
    let mut answer = HypercallAnswer::success([]);
    let last = PAGE_TABLE_STORAGE_BASE + PAGE_TABLE_STORAGE_BYTES - 8;
    answer.unsourced.push(unsourced(last));
    rt.apply_hypercall_answer(&call, answer);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "unsourced hypervisor write at 0x5000+0x8 targets a shared view")]
fn an_unsourced_write_into_a_shared_view_panics_in_debug() {
    let mut rt = Runtime::new(GuestMemory::new(0x4000), Budget::new(4), 100);
    let unit = rt.register_unit_with(|id| Idle { id });
    let child = AddressSpaceId::new(1);
    rt.create_address_space(child).unwrap();
    let views = [(AddressSpaceId::BOOT, 0x5000), (child, 0x5000)];
    rt.register_shared_mapping(1, 0x40, &views).unwrap();
    let mut answer = HypercallAnswer::success([]);
    answer.unsourced.push(unsourced(0x5000));
    rt.apply_hypercall_answer(&request(unit), answer);
}
