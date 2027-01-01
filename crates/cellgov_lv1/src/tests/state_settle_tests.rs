//! An answer whose memory writes or DMA window changes a register file of
//! the caller's memory cannot settle becomes a refusal.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region,
    RegisterStore, RegisterWord,
};
use cellgov_time::GuestTicks;

use super::settled;
use crate::{HypercallAnswer, HypercallDisposition, HypercallRefusal, HypercallRequest};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

fn refuse_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn settle_nothing(_: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    ended.is_empty()
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(SPAN.0, RegisterWord::UNKNOWN)],
        1,
        refuse_store,
        Some(settle_nothing),
    )
    .unwrap();
    mem
}

fn request() -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(3),
        number: 7,
        inputs: [0; 8],
        pc: 0x8000_0000_0000_1234,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn answer(writes: &[u64], changes: &[DmaWindowChange]) -> HypercallDisposition {
    let mut answer = HypercallAnswer::success([]);
    for &real in writes {
        answer.effects.push(Effect::SharedWriteIntent {
            range: ByteRange::new(GuestAddr::new(real), 4).unwrap(),
            bytes: WritePayload::new(vec![0; 4]),
            source: UnitId::new(0),
            source_time: GuestTicks::ZERO,
        });
    }
    answer.dma_windows.extend_from_slice(changes);
    HypercallDisposition::Answered(answer)
}

fn refused(disposition: &HypercallDisposition) -> bool {
    matches!(
        disposition,
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: 7,
            unit,
            pc: 0x8000_0000_0000_1234,
            what,
        }) if *unit == UnitId::new(3)
            && what.thing == "a memory write or DMA window change that a device register file cannot settle"
    )
}

/// A thread 1 bitmap address in the real mode region, 8-byte aligned.
const BITMAP: u64 = 0x0036_9200;

/// The `sc` of the kernel's event send
/// [OFW-4.93 lv2_kernel a:0x8000000000025a34].
const SEND_SC: u64 = 0x8000_0000_0002_5a34;

/// The registration of [`BITMAP`] by a 4.93 hypervisor, over a memory
/// whose one register file settles no change and whose DMA window lies
/// at `window_real`.
fn register_bitmap(window_real: u64) -> (crate::Hypervisor, HypercallDisposition) {
    let mut storage = GuestMemory::new(0x0037_0000);
    storage
        .apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
            real: window_real,
            ..WINDOW
        }))
        .unwrap();
    storage.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    storage
        .declare_registers_with_record(
            &[(SPAN.0, RegisterWord::UNKNOWN)],
            1,
            refuse_store,
            Some(settle_nothing),
        )
        .unwrap();
    let mut hv = crate::Hypervisor::new();
    hv.set_firmware("4.93");
    let mut registration = request();
    registration.unit = UnitId::new(1);
    registration.thread = Some(1);
    registration.number = cellgov_ps3_abi::lv1::call::CONFIGURE_IRQ_STATE_BITMAP;
    registration.inputs[..3].copy_from_slice(&[1, 1, BITMAP]);
    registration.pc = SEND_SC;
    let disposition = hv.dispatch_with(&registration, &storage);
    (hv, disposition)
}

#[test]
fn the_hypervisor_refuses_a_bitmap_registration_whose_write_a_file_cannot_settle() {
    let (hv, disposition) = register_bitmap(BITMAP & !0xFFF);
    assert!(matches!(
        disposition,
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { .. })
    ));
    assert_eq!(
        hv.refusal()
            .map(|r| matches!(r, HypercallRefusal::UnmodelledInput { .. })),
        Some(true)
    );
    assert!(hv.groups() == crate::Hypervisor::new().groups());
    let (hv, beside) = register_bitmap(0x1000);
    assert!(matches!(beside, HypercallDisposition::Answered(_)));
    assert_eq!(hv.refusal(), None);
    assert!(hv.groups() != crate::Hypervisor::new().groups());
}

#[test]
fn an_answer_whose_later_write_lands_in_a_window_the_file_cannot_settle_is_refused() {
    let beside = WINDOW.real + WINDOW.length;
    let into = WINDOW.real + 0x40;
    assert!(refused(&settled(
        &request(),
        &memory(),
        answer(&[beside, into], &[])
    )));
}

#[test]
fn an_answer_that_unmaps_a_window_the_file_cannot_settle_is_refused() {
    let unmap = DmaWindowChange::Unmap {
        bus: 1,
        device: 1,
        bus_address: WINDOW.bus_address,
        length: WINDOW.length,
    };
    assert!(refused(&settled(
        &request(),
        &memory(),
        answer(&[], &[unmap])
    )));
}

#[test]
fn an_answer_that_writes_into_a_window_the_file_cannot_settle_is_refused() {
    let into = WINDOW.real + 0x40;
    assert!(refused(&settled(
        &request(),
        &memory(),
        answer(&[into], &[])
    )));
}

#[test]
fn an_answer_that_ends_no_generation_stays_answered() {
    let beside = WINDOW.real + WINDOW.length;
    let other_device = DmaWindowChange::Close { bus: 1, device: 2 };
    let kept = settled(&request(), &memory(), answer(&[beside], &[other_device]));
    assert!(matches!(kept, HypercallDisposition::Answered(_)));
}
