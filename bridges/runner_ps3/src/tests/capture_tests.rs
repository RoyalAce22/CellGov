//! The frame check, the region mapping, the conversion, the capture
//! loop against an in-memory console, and the replay of a committed
//! capture, including the two changes it must refuse: one byte of the
//! frame, and a capture moved under another profile.

use cellgov_observation::console_profile::ConsoleProfiles;
use cellgov_observation::hardware_capture::{HardwareCaptureError, TRANSCRIPT_FILE};
use cellgov_testkit::scratch::ScratchDir;

use super::*;
use crate::console::STATUS_PATH;
use crate::memory_console::{package_on_disk, MemoryConsole, PACKAGED_FRAME};

const PROFILE: &str = "fixture-cex";

const PROFILES: &str = r#"
reference = "fixture-cex"

[load]
hot_c = 80
cool_c = 72
hdd_floor_mib = 1024
wait_poll_s = 15
wait_limit_s = 1800

[profile.fixture-cex]
models = ["CECH-20"]
kernel = "cex"
firmware = "4.93"
cfw = "EvilNAT"
cobra = "8.5"
debugger_attached = false

[profile.cech20-cex-492]
models = ["CECH-20"]
kernel = "cex"
firmware = "4.92"
cfw = "EvilNAT"
cobra = "8.5"
debugger_attached = false
"#;

pub(super) fn profiles() -> ConsoleProfiles {
    ConsoleProfiles::parse(PROFILES).expect("profiles")
}

fn facts() -> ConsoleFacts {
    ConsoleFacts {
        profile: PROFILE.to_string(),
        model: "CECH-2001A".to_string(),
        kernel: "cex".to_string(),
        firmware: "4.93".to_string(),
        cfw: "EvilNAT 4.93 PEX".to_string(),
        cobra: "8.5".to_string(),
        webman: Some("1.47.48t".to_string()),
        debugger_attached: false,
        load_at_start: None,
    }
}

pub(super) fn plan() -> (ScratchDir, CapturePlan) {
    let scratch = cellgov_testkit::scratch::scratch();
    let manifest_path = package_on_disk(&scratch);
    let manifest = manifest::load_console(&manifest_path).expect("manifest");
    let out = manifest_path
        .parent()
        .expect("test dir")
        .join("ps3")
        .join(PROFILE);
    let entry = crate::deploy::manifest_entry(&manifest_path, &manifest).expect("entry");
    let plan = CapturePlan {
        entry,
        manifest,
        out,
        harness_revision: "0123456789abcdef".to_string(),
        poll_ms: 500,
        reclaim: false,
        keep_deployed: false,
        recapture_reason: None,
        clear_with: "runner_ps3 cleanup --host 192.0.2.2".to_string(),
    };
    (scratch, plan)
}

/// The files the runner left on the console: all but the status page.
fn left_on_console(console: &MemoryConsole) -> Vec<&String> {
    console.files.keys().filter(|k| *k != STATUS_PATH).collect()
}

/// A status page whose `MEM:` line reads `mem`.
fn status_page(mem: &str) -> Vec<u8> {
    format!("<a class=\"s\" href=\"/browser.ps3$slaunch\">MEM: {mem}</a><br>").into_bytes()
}

/// A clean console at the XMB whose started test writes `frame`.
pub(super) fn console_writing(plan: &CapturePlan, frame: &[u8]) -> MemoryConsole {
    let mut console = MemoryConsole::empty();
    console.on_start = Some((plan.target().result_path, frame.to_vec()));
    console.polls_before_result = 1;
    console
        .files
        .insert(STATUS_PATH.to_string(), status_page("1,748 KB (XMB)"));
    console
}

pub(super) fn run_capture(
    console: &mut MemoryConsole,
    plan: &CapturePlan,
) -> Result<CaptureProvenance, RunnerPs3Error> {
    capture(
        console,
        plan,
        &facts(),
        &mut |_| {},
        &mut || Ok("2026-09-30T12:00:00Z".to_string()),
        &mut |_| Ok(true),
        &mut Transcript::new(),
    )
}

#[test]
fn only_one_whole_frame_passes_the_frame_check() {
    check_frame(PACKAGED_FRAME).expect("whole");
    for (bytes, said) in [
        (&b"CGOV\x00\x00"[..], "shorter than the 8-byte header"),
        (&b"VOGC\x00\x00\x00\x00"[..], "CGOV magic"),
        (
            &b"CGOV\x00\x00\x00\x04\x01\x02\x03"[..],
            "4-byte payload but 3",
        ),
        (
            &b"CGOV\x00\x00\x00\x02\x01\x02\x03"[..],
            "2-byte payload but 3",
        ),
    ] {
        match check_frame(bytes) {
            Err(RunnerPs3Error::Frame(message)) => assert!(message.contains(said), "{message}"),
            other => panic!("{said}: {other:?}"),
        }
    }
}

#[test]
fn a_manifest_that_cannot_make_a_comparable_observation_is_refused() {
    let base = plan().1.manifest;
    type Edit = fn(&mut ConsoleManifest);
    let edits: [(&str, Edit); 4] = [
        ("declares no region", |m| m.observe.memory_regions.clear()),
        ("names space 1", |m| m.observe.memory_regions[0].space = 1),
        ("declares zero bytes", |m| {
            m.observe.memory_regions[0].size = 0
        }),
        ("is declared twice", |m| {
            let copy = m.observe.memory_regions[0].clone();
            m.observe.memory_regions.push(copy);
        }),
    ];
    for (said, edit) in edits {
        let mut manifest = base.clone();
        edit(&mut manifest);
        match payload_regions(&manifest) {
            Err(RunnerPs3Error::Usage(message)) => assert!(message.contains(said), "{message}"),
            other => panic!("{said}: {other:?}"),
        }
    }
}

#[test]
fn a_frame_converts_to_the_consoles_observation_of_the_declared_regions() {
    let dir = cellgov_testkit::scratch::scratch();
    let frame = dir.join(FRAME_FILE);
    std::fs::write(&frame, PACKAGED_FRAME).expect("frame");
    let observation = frame_to_observation(&frame, &plan().1.manifest, "4.93").expect("converts");
    assert_eq!(observation.outcome, ObservedOutcome::Completed);
    assert_eq!(observation.memory_regions.len(), 1);
    assert_eq!(observation.memory_regions[0].name, "result");
    assert_eq!(observation.memory_regions[0].addr, 0);
    assert_eq!(
        observation.memory_regions[0].data,
        b"\x00\x00\x00\x00\x13\x37\xBA\xAD"
    );
    assert_eq!(observation.metadata.runner, RUNNER_PS3_CEX);
    assert_eq!(observation.runner_firmware.as_deref(), Some("4.93"));
    assert!(observation.state_hashes.is_none());
    assert!(observation.identity.is_empty());
}

#[test]
fn a_capture_writes_four_files_that_replay_and_leaves_the_console_restored() {
    let (_scratch, plan) = plan();
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    let record = run_capture(&mut console, &plan).expect("captured");
    assert_eq!(record.console.profile, PROFILE);
    assert_eq!(
        record.capture_id,
        record
            .frame
            .sha256
            .get(..12)
            .map_or_else(String::new, |digits| format!(
                "micro:spu_fixed_value#{digits}"
            ))
    );
    assert_eq!(
        record.microtest.sources.keys().collect::<Vec<_>>(),
        ["../../support/common/cgov_out.h", "ppu/main.c"],
        "the build and capture trees are not sources; the shared inputs are"
    );
    for file in [
        FRAME_FILE,
        OBSERVATION_FILE,
        PROVENANCE_FILE,
        TRANSCRIPT_FILE,
    ] {
        assert!(plan.out.join(file).is_file(), "{file}");
    }
    assert_eq!(
        std::fs::read(plan.out.join(FRAME_FILE)).expect("frame"),
        PACKAGED_FRAME
    );
    replay(&plan.out, &plan.entry, &profiles()).expect("the capture replays");
    assert_eq!(
        console.dirs.iter().collect::<Vec<_>>(),
        ["/dev_hdd0/game", "/dev_hdd0/tmp"]
    );
    assert!(left_on_console(&console).is_empty(), "{:?}", console.files);
    let transcript = std::fs::read_to_string(plan.out.join(TRANSCRIPT_FILE)).expect("transcript");
    assert!(transcript.contains("= console restored"), "{transcript}");
}

#[test]
fn an_existing_capture_is_refused_unless_recaptured_with_a_reason() {
    let (_scratch, mut plan) = plan();
    std::fs::create_dir_all(&plan.out).expect("out");
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    match run_capture(&mut console, &plan) {
        Err(RunnerPs3Error::Refused { clear_with, .. }) => {
            assert!(clear_with.contains("--recapture --reason"), "{clear_with}");
        }
        other => panic!("{other:?}"),
    }
    assert!(console.calls.is_empty(), "a refusal sends nothing");

    plan.recapture_reason = Some("the SPU image changed".to_string());
    let record = run_capture(&mut console, &plan).expect("recaptured");
    assert_eq!(
        record.recapture_reason.as_deref(),
        Some("the SPU image changed")
    );
}

#[test]
fn a_probe_that_sends_a_passive_only_call_is_refused_before_a_stale_result_is_cleared() {
    let (_scratch, plan) = plan();
    let package = Package::of(&plan.entry, &plan.manifest);
    let send = 0x3960_0000 | cellgov_ps3_abi::lv2::syscall::UART_SEND as u32;
    std::fs::write(
        &package.ps3_elf,
        crate::memory_console::ppu_elf(&[send, 0x4400_0002]),
    )
    .expect("relink");
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    let stale = plan.target().result_path;
    console.files.insert(stale.clone(), b"stale".to_vec());
    assert!(matches!(
        run_capture(&mut console, &plan),
        Err(RunnerPs3Error::PassiveOnlySyscall { .. })
    ));
    assert!(console.calls.is_empty(), "{:?}", console.calls);
    assert_eq!(console.files[&stale], b"stale");
}

#[test]
fn a_run_that_never_writes_its_result_times_out_cleans_up_and_writes_nothing() {
    let (_scratch, plan) = plan();
    let mut console = MemoryConsole::empty();
    let err = run_capture(&mut console, &plan).expect_err("no result");
    assert_eq!(err.exit_code(), crate::ExitCode::Timeout);
    assert!(!plan.out.exists());
    assert_eq!(
        console.dirs.iter().collect::<Vec<_>>(),
        ["/dev_hdd0/game", "/dev_hdd0/tmp"]
    );
    assert!(console.files.is_empty());
}

#[test]
fn a_title_that_never_returns_to_the_xmb_is_neither_fetched_nor_cleaned_up() {
    let (_scratch, plan) = plan();
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    console
        .files
        .insert(STATUS_PATH.to_string(), status_page("1,316 KB "));
    let err = run_capture(&mut console, &plan).expect_err("never back at the XMB");
    assert!(
        matches!(err, RunnerPs3Error::StillRunning { .. }),
        "{err:?}"
    );
    assert_eq!(err.exit_code(), crate::ExitCode::Timeout);
    assert!(!plan.out.exists());
    let result = format!("FETCH {}", plan.target().result_path);
    assert!(
        !console.calls.iter().any(|c| *c == result
            || c.starts_with("DELE")
            || c.starts_with("RMD")
            || c.contains("unmount")),
        "{:?}",
        console.calls
    );
}

#[test]
fn a_capture_waits_for_the_xmb_between_the_result_and_the_fetch() {
    let (_scratch, plan) = plan();
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    console
        .files
        .insert(STATUS_PATH.to_string(), status_page("1,316 KB "));
    console
        .later_status
        .push_back(status_page("1,748 KB (XMB)"));
    run_capture(&mut console, &plan).expect("captured");
    let transcript = std::fs::read_to_string(plan.out.join(TRANSCRIPT_FILE)).expect("transcript");
    let at = |decision: &str| {
        transcript.find(decision).unwrap_or_else(|| {
            panic!(
                "{decision:?} missing:
{transcript}"
            )
        })
    };
    let order = [
        at("= started"),
        at("= left the XMB after 1 poll(s)"),
        at("= result present after"),
        at("= back at the XMB after 1 poll(s)"),
        at("= captured"),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{transcript}");
}

#[test]
fn a_result_that_is_not_one_frame_is_a_frame_error_and_the_console_is_cleaned() {
    let (_scratch, plan) = plan();
    let mut console = console_writing(&plan, b"CGOV\x00\x00\x00\x08short");
    let err = run_capture(&mut console, &plan).expect_err("short frame");
    assert_eq!(err.exit_code(), crate::ExitCode::Frame);
    assert!(!plan.out.exists());
    assert!(left_on_console(&console).is_empty(), "{:?}", console.files);
}

#[test]
fn a_recapture_whose_frame_does_not_convert_leaves_the_old_capture_whole() {
    let (_scratch, mut plan) = plan();
    run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("first capture");
    plan.recapture_reason = Some("retake".to_string());
    let short = b"CGOV\x00\x00\x00\x04\x00\x00\x00\x00";
    let mut console = console_writing(&plan, short);
    let err = run_capture(&mut console, &plan).expect_err("4 bytes cannot hold an 8-byte region");
    assert_eq!(err.exit_code(), crate::ExitCode::Frame);
    replay(&plan.out, &plan.entry, &profiles()).expect("the old capture still replays");
    assert!(
        !staging_dir(&plan.out).exists(),
        "no staging directory remains"
    );
    assert!(left_on_console(&console).is_empty(), "{:?}", console.files);
}

#[test]
fn a_staging_entry_that_remains_is_in_the_transcript_by_its_name() {
    let (_scratch, plan) = plan();
    let staging = staging_dir(&plan.out);
    std::fs::create_dir_all(staging.parent().expect("a parent")).expect("the parent");
    std::fs::write(&staging, b"").expect("a file");
    let mut transcript = Transcript::new();
    capture(
        &mut console_writing(&plan, PACKAGED_FRAME),
        &plan,
        &facts(),
        &mut |_| {},
        &mut || Ok("2026-09-30T12:00:00Z".to_string()),
        &mut |_| Ok(true),
        &mut transcript,
    )
    .expect_err("no staging directory");
    let name = staging.file_name().expect("a name").to_string_lossy();
    let said: Vec<_> = transcript
        .lines()
        .iter()
        .filter_map(|line| line.split_once(" remains beside the capture directory: "))
        .filter_map(|(start, _)| start.split_once(" = "))
        .map(|(_, named)| named)
        .collect();
    assert_eq!(said, [name], "{}", transcript.render());
}

#[test]
fn a_cleanup_failure_after_the_capture_keeps_the_capture_and_exits_six() {
    let (_scratch, plan) = plan();
    let mut console = console_writing(&plan, PACKAGED_FRAME);
    console.unmount_status = Some(500);
    let err = run_capture(&mut console, &plan).expect_err("unmount fails");
    assert_eq!(err.exit_code(), crate::ExitCode::Cleanup);
    replay(&plan.out, &plan.entry, &profiles()).expect("the capture still stands");
}

#[test]
fn replay_refuses_a_changed_frame_byte() {
    let (_scratch, plan) = plan();
    run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("captured");
    let mut frame = PACKAGED_FRAME.to_vec();
    *frame.last_mut().expect("bytes") ^= 1;
    std::fs::write(plan.out.join(FRAME_FILE), frame).expect("rewrite");
    assert!(matches!(
        replay(&plan.out, &plan.entry, &profiles()),
        Err(RunnerPs3Error::Capture(
            HardwareCaptureError::FrameHash { .. }
        ))
    ));
}

#[test]
fn replay_refuses_a_capture_moved_under_another_profile() {
    let (_scratch, plan) = plan();
    run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("captured");
    let moved = plan.out.with_file_name("cech20-cex-492");
    std::fs::rename(&plan.out, &moved).expect("rename");
    assert!(matches!(
        replay(&moved, &plan.entry, &profiles()),
        Err(RunnerPs3Error::Capture(
            HardwareCaptureError::ProfileDirectory { .. }
        ))
    ));
}

#[test]
fn replay_refuses_an_observation_its_frame_does_not_reproduce() {
    let (_scratch, plan) = plan();
    run_capture(&mut console_writing(&plan, PACKAGED_FRAME), &plan).expect("captured");
    let path = plan.out.join(OBSERVATION_FILE);
    let text = std::fs::read_to_string(&path).expect("observation");
    std::fs::write(&path, format!("{text}\n")).expect("rewrite");
    match replay(&plan.out, &plan.entry, &profiles()) {
        Err(RunnerPs3Error::Frame(message)) => {
            assert!(
                message.ends_with("does not reproduce from its frame"),
                "{message}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn convert_names_an_untracked_profile() {
    let (_scratch, plan) = plan();
    let dir = cellgov_testkit::scratch::scratch();
    let frame = dir.join(FRAME_FILE);
    std::fs::write(&frame, PACKAGED_FRAME).expect("frame");
    let observation = convert(
        &frame,
        &plan.entry.manifest_path(),
        &profiles(),
        "cech20-cex-492",
    )
    .expect("tracked");
    assert_eq!(observation.runner_firmware.as_deref(), Some("4.92"));
    assert!(matches!(
        convert(&frame, &plan.entry.manifest_path(), &profiles(), "cech25"),
        Err(RunnerPs3Error::Profile(
            ConsoleProfileError::UnknownProfile { .. }
        ))
    ));
}
