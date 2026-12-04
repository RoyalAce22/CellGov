//! A capture whose microtest has no shared build inputs beside it is
//! refused by name, before the runner sends anything to the console.

use super::*;
use crate::memory_console::{package_on_disk, MemoryConsole};

#[test]
fn an_absent_common_directory_is_refused_by_name() {
    let scratch = cellgov_testkit::scratch::scratch();
    let test_dir = scratch.join("suite").join("ppu").join("probe");
    std::fs::create_dir_all(&test_dir).expect("test dir");
    match common_files(&test_dir) {
        Err(RunnerPs3Error::NoSharedInputs {
            test_dir: named,
            common,
        }) => {
            assert_eq!(named, test_dir);
            assert_eq!(common, test_dir.join(COMMON_FROM_TEST));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_capture_without_shared_inputs_is_refused_before_any_console_request() {
    let scratch = cellgov_testkit::scratch::scratch();
    let manifest_path = package_on_disk(&scratch);
    std::fs::remove_dir_all(scratch.join("support")).expect("remove common");
    let manifest = manifest::load_console(&manifest_path).expect("manifest");
    let entry = deploy::manifest_entry(&manifest_path, &manifest).expect("entry");
    let plan = CapturePlan {
        out: entry.dir.join("ps3").join("fixture-cex"),
        entry,
        manifest,
        harness_revision: "0123456789abcdef".to_string(),
        poll_ms: 500,
        reclaim: false,
        keep_deployed: false,
        recapture_reason: None,
        clear_with: "runner_ps3 cleanup --host 192.0.2.2".to_string(),
    };
    let facts = ConsoleFacts {
        profile: "fixture-cex".to_string(),
        model: "CECH-2001A".to_string(),
        kernel: "cex".to_string(),
        firmware: "4.93".to_string(),
        cfw: "EvilNAT 4.93 PEX".to_string(),
        cobra: "8.5".to_string(),
        webman: None,
        debugger_attached: false,
        load_at_start: None,
    };
    let mut console = MemoryConsole::empty();
    let refused = capture(
        &mut console,
        &plan,
        &facts,
        &mut |_| {},
        &mut || Ok("2026-09-30T12:00:00Z".to_string()),
        &mut |_| Ok(true),
        &mut Transcript::new(),
    );
    assert!(
        matches!(refused, Err(RunnerPs3Error::NoSharedInputs { .. })),
        "{refused:?}"
    );
    assert_eq!(console.calls, Vec::<String>::new());
    assert!(!plan.out.exists(), "{}", plan.out.display());
}
