//! The internal rules of lv1's policy manager for the kernel's requests.

use super::*;

#[test]
fn the_device_id_and_eeprom_requests_have_the_exact_and_masked_rules_of_the_image() {
    // The rules are data of the process of the dispatcher manager
    // [OFW-4.93 lv1 a:0x5D1740-0x5D178C] [OFW-4.93 lv1 a:0x5D18B0-0x5D18DC]
    // [OFW-4.93 lv1 a:0x5D1900-0x5D190C].
    let cases: [(_, &[_]); 2] = [
        (
            DEVICE_ID_ACCESS_RULES,
            &[
                (0x1050_0000_0300_0001, u64::MAX),
                (0x1070_0003_FF00_0001, u64::MAX),
                (0x1070_0005_FC00_0001, 0xFFF0_FFFF_FCFF_FFFF),
            ],
        ),
        (
            EEPROM_ACCESS_RULES,
            &[
                (0x1070_0003_FF00_0001, u64::MAX),
                (0x1070_0005_FC00_0001, 0xFFF0_FFFF_FCFF_FFFF),
                (0x1070_0003_FD00_0001, 0xFFF0_FFFF_FEFF_FFFF),
                (0x1070_0003_0000_0001, u64::MAX),
                (0x1050_0000_0300_0001, u64::MAX),
                (0x1070_0005_0100_0001, u64::MAX),
            ],
        ),
    ];
    for (rules, expected) in cases {
        let rules: Vec<_> = rules.iter().map(|rule| (rule.id, rule.mask)).collect();
        assert_eq!(rules, expected);
    }
}

#[test]
fn a_rule_permits_the_ids_that_agree_with_it_in_the_bits_of_its_mask() {
    // The check ANDs the id of the request and the id of the rule with the
    // mask, and compares the results [OFW-4.93 lv1 a:0x5C82F0-0x5C8350].
    let rule = AuthorityRule {
        id: 0x12,
        mask: 0xF0,
    };
    for (authority, permitted) in [(0x10, true), (0x1F, true), (0x22, false), (0x112, true)] {
        assert_eq!(rule.permits(authority), permitted, "{authority:#x}");
    }
}
