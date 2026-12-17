//! `fetch` and `convert` zero the manifest's identity ranges before
//! they write a file, as `capture` does.

use super::*;
use crate::memory_console::{identity_manifest, BLANKED_FRAME};

/// The observation JSON that `convert` prints for the frame `bytes`.
fn converted(bench: &mut Bench, bytes: &[u8]) -> String {
    let frame = bench.scratch.join("convert_in.bin");
    std::fs::write(&frame, bytes).expect("frame");
    let frame_arg = frame.display().to_string();
    let manifest = bench.manifest_arg();
    match bench
        .execute(&["convert", "--frame", &frame_arg, "--manifest", &manifest])
        .expect("convert")
    {
        Report::Convert { json, .. } => json,
        other => panic!("{other:?}"),
    }
}

#[test]
fn fetch_and_convert_zero_the_identity_ranges_of_the_frame() {
    let mut bench = Bench::new();
    std::fs::write(&bench.manifest, identity_manifest()).expect("manifest");
    bench.on_console("deploy", &[]).expect("deploy");
    bench.arm();
    bench.on_console("run", &[]).expect("run");
    let fetched = bench.scratch.join("frame.bin");
    let fetched_arg = fetched.display().to_string();
    bench
        .on_console("fetch", &["--out", &fetched_arg])
        .expect("fetch");
    assert_eq!(std::fs::read(&fetched).expect("fetched"), BLANKED_FRAME);

    let raw = converted(&mut bench, PACKAGED_FRAME);
    assert_eq!(raw, converted(&mut bench, BLANKED_FRAME));
    // Payload bytes 4 and 5 are zero, the rest of the frame stays.
    assert!(raw.contains("00000000 0000baad"), "{raw}");
}
