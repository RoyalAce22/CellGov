use super::*;

const SC: u64 = 0x40;
const LR_4_93: u64 = 0x44;
const LR_3_70: u64 = 0x48;

/// The second value of a node that names "3.70" and "4.93", with one
/// discarding site in the kernel of each.
const TWO_FIRMWARE: SecondValue = SecondValue::Unobserved {
    discarded_by: &[
        ReadSite {
            firmware: "3.70",
            sc: SC,
            lr: LR_3_70,
        },
        ReadSite {
            firmware: "4.93",
            sc: SC,
            lr: LR_4_93,
        },
    ],
};

#[test]
fn a_two_firmware_node_answers_each_discarding_site_only_at_its_own_firmware() {
    let cases: &[(&str, u64, u64, Option<u64>)] = &[
        ("3.70", SC, LR_3_70, Some(0)),
        ("3.70", SC, LR_4_93, None),
        ("4.93", SC, LR_3_70, None),
        ("4.93", SC, LR_4_93, Some(0)),
        ("4.93", SC + 4, LR_4_93, None),
    ];
    for &(firmware, sc, lr, want) in cases {
        assert_eq!(
            TWO_FIRMWARE.at(firmware, sc, lr),
            want,
            "{firmware} sc {sc:#x} lr {lr:#x}"
        );
    }
    assert_eq!(SecondValue::Given(7).at("1.50", SC, LR_3_70), Some(7));
}
