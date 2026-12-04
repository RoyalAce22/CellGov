use super::*;

/// [OFW-4.93 lv1 a:0x2BFE1C-0x2BFE28] `li 1; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn a_failed_destruct_check_returns_no_entry_with_r3_marked() {
    assert_eq!(IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3, 0x0000_0001_FFFF_FFFA);
}
