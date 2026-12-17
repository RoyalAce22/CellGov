use std::ops::Range;

use super::*;
use crate::observation::{NamedMemoryRegion, ObservedOutcome};
use crate::test_support::obs;

fn observation(regions: &[(u64, &[u8])]) -> Observation {
    obs(
        ObservedOutcome::Completed,
        regions
            .iter()
            .enumerate()
            .map(|(index, (addr, data))| NamedMemoryRegion {
                name: format!("r{index}"),
                addr: *addr,
                data: data.to_vec(),
            })
            .collect(),
        vec![],
    )
}

fn context(identity_ranges: Vec<Range<u64>>) -> ClassifierContext {
    ClassifierContext {
        identity_ranges,
        ..ClassifierContext::default()
    }
}

fn data(observation: &Observation) -> Vec<Vec<u8>> {
    observation
        .memory_regions
        .iter()
        .map(|r| r.data.clone())
        .collect()
}

#[test]
fn waive_identity_zeroes_only_the_runs_an_identity_range_wholly_holds() {
    let mut console = observation(&[(0x1000, &[1, 5, 5, 4, 0, 0, 7, 8]), (0x2000, &[7, 7, 3, 4])]);
    let mut ours = observation(&[
        (0x1000, &[1, 0xAA, 0xBB, 4, 0xCC, 0xDD, 0xEE, 8]),
        (0x2000, &[0x11, 0x22, 3, 5]),
    ]);
    // 0x1001..0x1003 holds a whole run, 0x1004..0x1006 holds part of the
    // run 0x1004..0x1007, and 0x2000..0x2002 holds a whole run of the
    // second region.
    let ctx = context(vec![0x1001..0x1003, 0x1004..0x1006, 0x2000..0x2002]);
    assert_eq!(waive_identity(&mut console, &mut ours, &ctx), 4);
    assert_eq!(
        data(&console),
        [vec![1, 0, 0, 4, 0, 0, 7, 8], vec![0, 0, 3, 4]]
    );
    assert_eq!(
        data(&ours),
        [vec![1, 0, 0, 4, 0xCC, 0xDD, 0xEE, 8], vec![0, 0, 3, 5]]
    );
}

#[test]
fn waive_identity_leaves_regions_whose_count_or_address_differs() {
    let first_word = 0x1000..0x1004;
    let ctx = context(vec![first_word]);
    let mut console = observation(&[(0x1000, &[0, 0])]);
    let mut moved = observation(&[(0x3000, &[1, 1])]);
    assert_eq!(waive_identity(&mut console, &mut moved, &ctx), 0);
    assert_eq!(data(&moved), [vec![1, 1]]);
    let mut two = observation(&[(0x1000, &[1, 1]), (0x2000, &[1])]);
    assert_eq!(waive_identity(&mut console, &mut two, &ctx), 0);
    assert_eq!(data(&two), [vec![1, 1], vec![1]]);
}

#[test]
fn waive_identity_leaves_a_run_whose_guest_end_does_not_fit_in_u64() {
    let last_byte = u64::MAX - 1..u64::MAX;
    let ctx = context(vec![last_byte]);
    let mut console = observation(&[(u64::MAX - 1, &[3, 0, 0, 0])]);
    let mut ours = observation(&[(u64::MAX - 1, &[5, 0, 0, 9])]);
    assert_eq!(waive_identity(&mut console, &mut ours, &ctx), 1);
    assert_eq!(data(&console), [vec![0, 0, 0, 0]]);
    assert_eq!(data(&ours), [vec![0, 0, 0, 9]]);
}

#[test]
fn identity_context_holds_the_manifest_identity_ranges_at_guest_addresses() {
    let m = crate::manifest::parse_console(
        r#"
[test]
name = "t"

[observe]
memory_regions = [{ name = "r", addr = 0x1000, size = 8 }]

[expect]
outcome = "completed"

[ps3]
identity = [{ region = "r", offset = 2, size = 3, reason = "mac" }]
"#,
    )
    .expect("parses");
    let declared = 0x1002..0x1005;
    assert_eq!(identity_context(&m), context(vec![declared]));
    let mut console = observation(&[(0x1000, &[0, 0, 9, 9, 9, 0, 0, 0])]);
    let mut ours = observation(&[(0x1000, &[0, 0, 5, 6, 7, 0, 0, 0])]);
    assert_eq!(waive_declared_identity(&mut console, &mut ours, &m), 3);
    assert_eq!(data(&console), [vec![0; 8]]);
    assert_eq!(data(&ours), [vec![0; 8]]);
}

#[test]
fn touching_identity_ranges_hold_a_run_that_crosses_from_one_into_the_next() {
    let m = crate::manifest::parse_console(
        r#"
[test]
name = "t"

[observe]
memory_regions = [{ name = "r", addr = 0x1000, size = 8 }]

[expect]
outcome = "completed"

[ps3]
identity = [
  { region = "r", offset = 5, size = 1, reason = "apart" },
  { region = "r", offset = 2, size = 2, reason = "idps word" },
  { region = "r", offset = 0, size = 2, reason = "mac" },
]
"#,
    )
    .expect("parses");
    let merged = 0x1000..0x1004;
    assert_eq!(identity_context(&m), context(vec![merged, 0x1005..0x1006]));
    let mut console = observation(&[(0x1000, &[8, 8, 8, 8, 0, 8, 0, 0])]);
    let mut ours = observation(&[(0x1000, &[1, 2, 3, 4, 0, 6, 0, 0])]);
    assert_eq!(waive_declared_identity(&mut console, &mut ours, &m), 5);
    assert_eq!(data(&console), [vec![0; 8]]);
    assert_eq!(data(&ours), [vec![0; 8]]);
}
