//! What a transfer reaches inside one slot of the SPU thread window.

use cellgov_ps3_abi::hw::spu::{
    SPU_IN_MBOX_OFFSET, SPU_LS_SIZE, SPU_SIG_NOTIFY_1_OFFSET, SPU_SIG_NOTIFY_2_OFFSET,
};
use cellgov_ps3_abi::lv2::spu::thread_window::PROBLEM_STATE;

use super::*;

const EA: u64 = 0xF010_0040;
const LS_END: u64 = SPU_LS_SIZE as u64;

fn register(offset: u32) -> u64 {
    PROBLEM_STATE + u64::from(offset)
}

#[test]
fn each_offset_classifies_to_its_slot_target_or_a_data_storage_refusal() {
    use DmaDirection::{Get, Put};
    use WindowSlotTarget::{InboundMailbox, LocalStore, Signal1, Signal2};
    let refused = Err(MfcCommandError::DataStorage { ea: EA });
    let cases: [(
        u64,
        u64,
        DmaDirection,
        Result<WindowSlotTarget, MfcCommandError>,
    ); 13] = [
        (0, 16, Get, Ok(LocalStore { lsa: 0 })),
        (0x40, 16, Put, Ok(LocalStore { lsa: 0x40 })),
        (
            LS_END - 16,
            16,
            Get,
            Ok(LocalStore {
                lsa: (LS_END - 16) as u32,
            }),
        ),
        (LS_END - 8, 16, Put, refused),
        (register(SPU_SIG_NOTIFY_1_OFFSET), 4, Put, Ok(Signal1)),
        (register(SPU_SIG_NOTIFY_2_OFFSET), 4, Put, Ok(Signal2)),
        (register(SPU_IN_MBOX_OFFSET), 4, Put, Ok(InboundMailbox)),
        (register(SPU_SIG_NOTIFY_1_OFFSET), 4, Get, refused),
        (register(SPU_SIG_NOTIFY_1_OFFSET), 8, Put, refused),
        (register(0), 4, Put, refused),
        (LS_END, 4, Put, refused),
        (u64::MAX - 1, 4, Put, refused),
        (
            register(SPU_SIG_NOTIFY_1_OFFSET) + (1 << 32),
            4,
            Put,
            refused,
        ),
    ];
    for (offset, len, direction, expected) in cases {
        assert_eq!(
            classify_window_offset(offset, len, direction, EA),
            expected,
            "offset 0x{offset:x} len {len} {direction:?}"
        );
    }
}
