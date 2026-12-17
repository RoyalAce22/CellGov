//! The capture checks against a capture whose `[ps3] identity` ranges
//! the console runner zeroed: a known defect's case, and a case that
//! must match.

use cellgov_compare::console_profile::ConsoleProfiles;
use cellgov_compare::hardware_capture;
use cellgov_compare::manifest;

use super::hardware_match_tests::{capture_frame_problems, region_difference};
use super::*;

/// The microtest whose committed capture declares an identity range:
/// the open PSID that `sys_ss_get_open_psid` writes.
const OPEN_PSID: &str = "lv2_ss_open_psid";

/// A one-region manifest of 28 payload bytes with synthetic identity
/// ranges: half of word 1, all of word 2 and all of word 3.
const IDENTITY_MANIFEST: &str = r#"[test]
name = "hand_built"

[observe]
memory_regions = [
  { name = "result", addr = 0, size = 28 },
]

[expect]
outcome = "completed"

[ps3]
identity = [
  { region = "result", offset = 4, size = 2, reason = "synthetic identity" },
  { region = "result", offset = 8, size = 4, reason = "synthetic identity" },
  { region = "result", offset = 12, size = 4, reason = "synthetic identity" },
]
"#;

/// The CGOV frame of `words`.
fn frame(words: &[u32]) -> Vec<u8> {
    let mut frame = b"CGOV".to_vec();
    frame.extend_from_slice(&(4 * words.len() as u32).to_be_bytes());
    for word in words {
        frame.extend_from_slice(&word.to_be_bytes());
    }
    frame
}

#[test]
fn a_known_defect_capture_check_leaves_out_the_zeroed_identity_words() {
    static CASE: Case = Case {
        name: "hand_built",
        max_steps: 1,
        fields: &[
            ("status", Exact(0)),
            ("listed_half_identity", Exact(1)),
            ("listed_identity", Exact(2)),
            ("unlisted_identity", Exact(3)),
            ("listed_free", cases::Any),
            ("listed_wrong", Exact(5)),
            ("listed_nonzero", NonZero),
        ],
    };
    let m = manifest::parse_console(IDENTITY_MANIFEST).expect("the manifest parses");
    let listed: &[(u32, &[usize])] = &[(7, &[1, 2]), (9, &[4, 5, 6])];
    let ours = frame(&[0, 0xABCD_0001, 2, 9, 9, 9, 9]);
    let console = [0, 1, 0, 7, 4, 5, 6];

    // Word 3 differs only inside an identity range, and word 2, which
    // an identity range covers whole, is not judged stale. Word 1 is
    // right once its identity half is zeroed, so its row is stale.
    assert_eq!(
        capture_frame_problems(&CASE, listed, &ours, &console, &m),
        vec![
            "word 1 (listed_half_identity) is right, so #7 no longer reproduces there; \
             drop 1 from its KNOWN_DEFECTS entry"
                .to_string()
        ]
    );
}

#[test]
fn the_open_psid_capture_check_waives_its_identity_range_and_no_byte_past_it() {
    let suite = cellgov_micro_suite::micro_suite!();
    let profiles =
        ConsoleProfiles::load(&suite.profiles_path()).expect("the tracked profiles load");
    let capture = suite
        .reference_capture_dir(OPEN_PSID)
        .unwrap_or_else(|e| panic!("{e}"))
        .expect("the open PSID capture is committed");
    let m = manifest::load_console(&manifest_path(OPEN_PSID)).expect("the manifest parses");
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
    // The probe pre-fills the PSID buffer with 0xEE.
    let with_fill = |at: std::ops::Range<usize>| {
        let mut ours = console.memory_regions.clone();
        ours[0].data[at].fill(0xEE);
        ours
    };

    assert_eq!(
        region_difference(console.clone(), with_fill(span.clone()), &m),
        None
    );
    // One byte on each side, so a waiver one byte too wide is caught.
    for at in [span.start - 1, span.end] {
        assert!(
            region_difference(console.clone(), with_fill(at..at + 1), &m).is_some(),
            "byte {at}"
        );
    }
}
