//! The identity ranges of a capture. The capture zeroes them in the frame
//! before it writes the frame, and hashes the zeroed bytes. The replay
//! refuses a committed frame with a nonzero byte in one.

use super::tests::{console_writing, plan, profiles, run_capture};
use super::*;
use crate::memory_console::{identity_manifest, BLANKED_FRAME, PACKAGED_FRAME};

/// Write [`identity_manifest`] over the test's manifest and give the
/// plan the same manifest.
fn declare_identity(plan: &mut CapturePlan) {
    let text = identity_manifest();
    std::fs::write(plan.entry.manifest_path(), &text).expect("manifest");
    plan.manifest = manifest::parse_console(&text).expect("the identity manifest parses");
}

#[test]
fn a_capture_commits_and_hashes_its_frame_with_the_identity_ranges_zeroed() {
    let (_scratch, mut plan) = plan();
    declare_identity(&mut plan);
    let record = run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("captured");
    assert_eq!(
        std::fs::read(plan.out.join(FRAME_FILE)).expect("frame"),
        BLANKED_FRAME
    );
    assert_eq!(record.frame.bytes, BLANKED_FRAME.len() as u64);
    // The replay loads the capture, which checks the recorded hash
    // against the committed frame.
    replay(&plan.out, &plan.entry, &profiles()).expect("the capture replays");
    let committed = hardware_capture::load(&plan.out, &profiles()).expect("loads");
    assert_eq!(committed.frame, BLANKED_FRAME);
    assert_eq!(
        committed.observation.memory_regions[0].data,
        b"\x00\x00\x00\x00\x00\x00\xBA\xAD"
    );
}

#[test]
fn replay_refuses_a_committed_frame_with_a_nonzero_identity_byte() {
    let (_scratch, plan) = plan();
    run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("captured");
    replay(&plan.out, &plan.entry, &profiles()).expect("no identity range yet");
    std::fs::write(plan.entry.manifest_path(), identity_manifest()).expect("manifest");
    match replay(&plan.out, &plan.entry, &profiles()) {
        Err(RunnerPs3Error::Frame(message)) => assert!(
            message.ends_with(
                "holds a nonzero byte at offset 4 of region \"result\", inside an identity range"
            ),
            "{message}"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn blank_identity_refuses_a_range_the_frame_does_not_hold() {
    let manifest = manifest::parse_console(&identity_manifest().replace(
        "{ name = \"result\", addr = 0, size = 8 }",
        "{ name = \"result\", addr = 0, size = 8, payload_offset = 4 }",
    ))
    .expect("parses");
    let mut frame = PACKAGED_FRAME.to_vec();
    match blank_identity(&mut frame, &manifest) {
        Err(RunnerPs3Error::Frame(message)) => assert_eq!(
            message,
            "the frame does not hold identity range 0 of region \"result\""
        ),
        other => panic!("{other:?}"),
    }
}
