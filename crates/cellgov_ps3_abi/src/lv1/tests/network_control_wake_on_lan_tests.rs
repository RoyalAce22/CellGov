use super::*;

/// [OFW-4.93 lv1 a:0x24450C-0x24452C].
#[test]
fn the_selectors_1_to_8_have_a_case_and_no_other_selector_has_one() {
    let cases = [
        (0, None),
        (1, Some(WakeSelector::MagicPacket)),
        (2, Some(WakeSelector::IpAddress)),
        (3, Some(WakeSelector::ListedAddress)),
        (4, Some(WakeSelector::Add(WakeList::Multicast))),
        (5, Some(WakeSelector::Remove(WakeList::Multicast))),
        (6, Some(WakeSelector::Add(WakeList::Unicast))),
        (7, Some(WakeSelector::Remove(WakeList::Unicast))),
        (8, Some(WakeSelector::WakePacket)),
        (9, None),
        ((1 << 32) | 1, None),
    ];
    assert_eq!(cases.len(), 11);
    for (selector, case) in cases {
        assert_eq!(wake_selector(selector), case, "selector {selector:#x}");
    }
}

/// - Unicast: [OFW-4.93 lv1 a:0x244820-0x244850].
/// - Multicast: [OFW-4.93 lv1 a:0x2448B4-0x2448E4].
#[test]
fn each_list_takes_only_a_48_bit_address_of_its_kind() {
    // The address, then whether the unicast and the multicast list take it.
    let cases = [
        (0, false, false),
        (1, true, false),
        (0x0200_0000_0001, true, false),
        (0x0100_5E00_0001, false, true),
        (0xFEFF_FFFF_FFFF, true, false),
        (0xFFFF_FFFF_FFFE, false, true),
        (0xFFFF_FFFF_FFFF, false, false),
        (0x0001_0200_0000_0001, false, false),
        (0x0001_0100_5E00_0001, false, false),
        (u64::MAX, false, false),
    ];
    assert_eq!(cases.len(), 10);
    for (address, unicast, multicast) in cases {
        assert_eq!(
            [WakeList::Unicast, WakeList::Multicast]
                .map(|list| wake_address_is_legal(list, address)),
            [unicast, multicast],
            "address {address:#x}"
        );
    }
}
