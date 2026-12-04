//! The last bytes of the two JSON files a boot writes: the observation
//! ends at its closing brace, and the boot summary ends with one
//! newline after it.

use std::path::Path;

use super::*;

const PROCESS_EXIT_TOML: &str = r#"
[title]
content_id = "NPAA00001"
short_name = "proc-exit-fixture"
display_name = "Process-exit checkpoint fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "psn-hdd"
system_ver = "4.93"

[checkpoint]
kind = "process-exit"
"#;

fn tail(bytes: &[u8]) -> &[u8] {
    &bytes[bytes.len().saturating_sub(2)..]
}

#[test]
fn the_observation_ends_at_its_closing_brace() {
    let dir = cellgov_testkit::scratch::scratch_labeled("observation_tail");
    let out = dir.join("observation.json");
    let spaces: cellgov_compare::SpaceSnapshots = [(
        cellgov_compare::AddressSpaceId::new(0),
        cellgov_mem::GuestMemory::new(0x1000),
    )]
    .into_iter()
    .collect();
    save_boot_observation(ObservationInputs {
        path: out.to_str().unwrap(),
        elf_data: &[],
        final_spaces: &spaces,
        outcome: cellgov_compare::BootOutcome::ProcessExit,
        steps: 0,
        manifest_regions: Some(&[]),
        tty_log: &[],
        identity: &cellgov_compare::RunIdentity::default(),
        sink: &crate::NullSink,
    })
    .expect("an empty region list saves");
    let bytes = std::fs::read(&out).expect("read observation");
    assert_eq!(bytes.last(), Some(&b'}'), "tail {:?}", tail(&bytes));
}

#[test]
fn the_boot_summary_ends_with_one_newline_after_its_closing_brace() {
    let dir = cellgov_testkit::scratch::scratch_labeled("summary_tail");
    let out = dir.join("boot_summary.json");
    let title = crate::manifest::TitleManifest::load_from_text(
        PROCESS_EXIT_TOML,
        Path::new("title_manifests/proc-exit-fixture.toml"),
    )
    .expect("fixture manifest loads");
    save_boot_summary_json(BootSummaryInputs {
        path: out.to_str().unwrap(),
        title: &title,
        outcome: cellgov_compare::BootOutcome::ProcessExit,
        steps: 1,
        step_budget: cellgov_time::Budget::new(1),
        host_invariant_breaks: 0,
        identity: cellgov_compare::RunIdentity::default(),
        sink: &crate::NullSink,
    })
    .expect("a consistent summary saves");
    let bytes = std::fs::read(&out).expect("read summary");
    assert_eq!(tail(&bytes), b"}\n");
}
