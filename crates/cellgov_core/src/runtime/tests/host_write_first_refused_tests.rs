//! The one rule that names the write of a refused set of host writes.

use cellgov_mem::{ByteRange, GuestAddr};

use super::*;

const A: AddressSpaceId = AddressSpaceId::BOOT;
const B: AddressSpaceId = AddressSpaceId::new(1);

struct Case {
    name: &'static str,
    /// Each target's space and start address.
    targets: &'static [(AddressSpaceId, u64)],
    /// The start addresses that the judge refuses alone, and in any set.
    refused_alone: &'static [u64],
    /// The spaces whose judge refuses a set of two or more targets.
    refused_together: &'static [AddressSpaceId],
    /// The named target's space and address, and the count of ranges in
    /// the judgement whose refusal the result carries.
    expected: Option<(AddressSpaceId, u64, usize)>,
}

const CASES: &[Case] = &[
    Case {
        name: "alone refusal names the first target refused alone, not the first of its space",
        targets: &[(A, 0x100), (A, 0x200), (A, 0x300)],
        refused_alone: &[0x200, 0x300],
        refused_together: &[],
        expected: Some((A, 0x200, 1)),
    },
    Case {
        name: "joint refusal only names the first target of its space",
        targets: &[(B, 0x100), (A, 0x200), (B, 0x300)],
        refused_alone: &[],
        refused_together: &[B],
        expected: Some((B, 0x100, 2)),
    },
    Case {
        name: "settled set names nothing",
        targets: &[(A, 0x100), (B, 0x200)],
        refused_alone: &[],
        refused_together: &[],
        expected: None,
    },
    Case {
        name: "settled space is passed over for a later refusing space",
        targets: &[(A, 0x100), (B, 0x200), (A, 0x300)],
        refused_alone: &[0x200],
        refused_together: &[],
        expected: Some((B, 0x200, 1)),
    },
    Case {
        name: "spaces are taken in the order of their first target",
        targets: &[(B, 0x100), (A, 0x200), (B, 0x300)],
        refused_alone: &[0x200, 0x300],
        refused_together: &[],
        expected: Some((B, 0x300, 1)),
    },
];

#[test]
fn first_refused_names_the_target_the_rule_orders_first() {
    for case in CASES {
        let targets: Vec<(AddressSpaceId, ByteRange)> = case
            .targets
            .iter()
            .map(|&(space, addr)| (space, ByteRange::new(GuestAddr::new(addr), 8).unwrap()))
            .collect();
        let got = first_refused(
            &targets,
            |&t| t,
            |space, ranges| {
                let alone = ranges
                    .iter()
                    .any(|r| case.refused_alone.contains(&r.start().raw()));
                let together = ranges.len() > 1 && case.refused_together.contains(&space);
                (alone || together).then_some(ranges.len())
            },
        )
        .map(|(&(space, range), judged)| (space, range.start().raw(), judged));
        assert_eq!(got, case.expected, "{}", case.name);
    }
}
