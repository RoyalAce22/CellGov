use super::*;

/// [OFW-4.93 lv1 a:0x2C06B0] `cmpldi cr7, r27, 0x3f`.
#[test]
fn the_largest_accepted_interrupt_id_is_63() {
    assert_eq!(IO_IRQ_INTERRUPT_ID_MAX, 0x3F);
}

/// [OFW-4.93 lv1 a:0x2C092C-0x2C093C] `li 1; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn an_interrupt_id_above_63_returns_no_entry_with_r3_marked() {
    assert_eq!(IO_IRQ_OUTLET_ID_R3, 0x0000_0001_FFFF_FFFA);
}

/// [OFW-4.93 lv1 a:0x2C0940-0x2C094C] `li 1; sldi 32; oris 0xffff; ori 0xfff7`.
#[test]
fn a_failed_bind_returns_busy_with_r3_marked() {
    assert_eq!(IO_IRQ_OUTLET_BUSY_R3, 0x0000_0001_FFFF_FFF7);
}
