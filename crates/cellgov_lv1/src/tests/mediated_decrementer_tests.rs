use super::*;

fn take_with(decrementer: Option<u32>) -> MediatedTake {
    MediatedTake {
        decrementer,
        ..take(TAKE_PC, TAKE_MSR)
    }
}

#[test]
fn a_take_clears_dec_only_where_it_is_negative_and_whatever_the_mask() {
    // lv1's handler tests the decrementer with a signed word compare
    // [OFW-4.93 lv1 a:0x2C632C-0x2C6334], and writes DEC = 0 for a negative
    // one [OFW-4.93 lv1 a:0x1B88-0x1BA0]. It does so before its shadow test
    // [OFW-4.93 lv1 a:0x1A68] [OFW-4.93 lv1 a:0x1A84-0x1AD4].
    let rows = [
        (0, false),
        (0x7FFF_FFFF, false),
        (0x8000_0000, true),
        (0xFFFF_FFFF, true),
    ];
    for (decrementer, clears_decrementer) in rows {
        let entries = [
            (0, MediatedEntry::Resume { clears_decrementer }),
            (PLUG_BIT, MediatedEntry::Vector { clears_decrementer }),
        ];
        for (mask, entry) in entries {
            let mut hv = requested();
            assert_eq!(
                hv.take_mediated_external(&take_with(Some(decrementer)), &storage(mask)),
                Ok(entry),
                "decrementer {decrementer:#x} mask {mask:#x}"
            );
            assert_eq!(hv.refusal(), None);
        }
    }
}

#[test]
fn a_take_on_a_unit_with_no_decrementer_is_a_refusal() {
    let mut hv = requested();
    assert_eq!(
        hv.take_mediated_external(&take_with(None), &storage(PLUG_BIT)),
        Err(refusal(
            TAKE_PC,
            "a take on a unit that gives no decrementer"
        ))
    );
}
