use super::*;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The bitmap of kernel thread 0 under firmware 4.93: +0x1C0 of its
/// record, which the console capture `lv2_logical_ppe_record` places at
/// 0x8000000000368f80.
const THREAD_0_BITMAP: u64 = 0x0036_9140;

/// The 4.93 kernel's call for thread 0: `sc 1` [OFW-4.93 lv2_kernel a:0x8000000000007d78].
fn request() -> HypercallRequest {
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id");
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[ppe_id, 0, THREAD_0_BITMAP]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONFIGURE_IRQ_STATE_BITMAP,
        inputs,
        pc: 0x8000_0000_0000_7d78,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(52_117),
        time_base: 0,
    }
}

#[test]
fn a_handler_row_firmware_with_no_real_mode_size_source_is_refused() {
    let r = request();
    let storage = GuestMemory::new(0x0037_0000);
    let bitmaps = IrqStateBitmapState::default();
    let regions = MemoryState::default();
    let configure = |real_mode_size: fn(&str) -> Option<u64>| {
        configure_bitmap_with(
            &r,
            Some("4.93"),
            &bitmaps,
            &regions,
            &storage,
            real_mode_size,
        )
    };
    let HypercallDisposition::Answered(answer) = configure(memory::real_mode_size) else {
        panic!("the 4.93 call with the real mode size of the 4.93 tree is a refusal");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        configure(|_: &str| None),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: CONFIGURE_IRQ_STATE_BITMAP,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled(
                "an interrupt state bitmap at a firmware with an unknown real mode size"
            ),
        })
    );
}
