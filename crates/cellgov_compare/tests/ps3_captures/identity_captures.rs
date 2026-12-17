//! The baseline check against a capture whose `[ps3] identity` range
//! the console runner zeroed: an emulator's own answer in the range is
//! not a disagreement with the console.

use cellgov_compare::hardware_capture;
use cellgov_compare::manifest;

use super::{check_baseline, hex, microtests, tracked_profiles, PEER_TABLE};

/// The microtest whose committed capture declares an identity range:
/// the open PSID that `sys_ss_get_open_psid` writes.
const OPEN_PSID: &str = "lv2_ss_open_psid";

#[test]
fn a_baseline_check_waives_the_open_psid_and_no_byte_past_it() {
    let profiles = tracked_profiles();
    let entry = microtests()
        .remove(OPEN_PSID)
        .expect("the open PSID microtest");
    let m = manifest::load_console(&entry.dir.join("manifest.toml"))
        .unwrap_or_else(|e| panic!("{OPEN_PSID}: {e}"));
    let capture = entry.capture_dir(&profiles.reference);
    let console = hardware_capture::load(&capture, &profiles)
        .unwrap_or_else(|e| panic!("{}: {e}", capture.display()))
        .observation;
    let [range] = m.ps3.identity.as_slice() else {
        panic!(
            "{OPEN_PSID} declares one identity range: {:?}",
            m.ps3.identity
        );
    };
    let span = range.offset as usize..(range.offset + range.size) as usize;
    assert_eq!(console.memory_regions.len(), 1);
    assert_eq!(
        console.memory_regions[0].data[span.clone()],
        vec![0; span.len()]
    );
    // An emulator answers a PSID of its own: RPCS3 `sys_ss.cpp`
    // `sys_ss_get_open_psid` writes the PSID its configuration holds.
    let check = |at: std::ops::Range<usize>| {
        let mut peer = console.clone();
        peer.memory_regions[0].data[at].fill(0xA5);
        let mut problems = Vec::new();
        check_baseline(OPEN_PSID, "llvm", &console, peer, &m, &[], &mut problems);
        problems
    };

    assert_eq!(check(span.clone()), Vec::<String>::new());
    // One byte on each side, so a waiver one byte too wide is caught.
    for at in [span.start - 1, span.end] {
        let console_byte = hex(&console.memory_regions[0].data[at..at + 1]);
        assert_eq!(
            check(at..at + 1),
            vec![format!(
                "{OPEN_PSID}: unclassified, add to {PEER_TABLE}: result\tllvm\t{at}\t1\t{console_byte}\ta5\t<class>\t<note>"
            )]
        );
    }
}
