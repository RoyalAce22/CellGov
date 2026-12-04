use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

/// [OFW-4.93 lv1 a:0x2E27EC-0x2E27F8] `li 1; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn a_failed_lookup_returns_no_entry_with_r3_marked() {
    assert_eq!(
        SEND_EVENT_NO_ENTRY_R3,
        (1u64 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}
