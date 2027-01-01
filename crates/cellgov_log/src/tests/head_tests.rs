use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::mask::CommandLine;

#[test]
fn the_version_line_names_the_commit_the_changed_files_the_profile_and_the_feature() {
    let rows = [
        ("no", false, false, "1.2.3, commit 3f2a91c7e, release"),
        (
            "yes",
            false,
            true,
            "1.2.3, commit 3f2a91c7e, changed files, release, decrypt",
        ),
        (
            "unknown",
            true,
            false,
            "1.2.3, commit 3f2a91c7e, changed files unknown, debug",
        ),
    ];
    for (changed, debug, decrypt, text) in rows {
        let build = Build {
            version: "1.2.3",
            commit: "3f2a91c7e",
            changed,
            debug,
            decrypt,
        };
        assert_eq!(build.text(), text);
    }
}

#[test]
fn a_head_has_each_field_in_its_order_and_says_unknown_for_a_missing_value() {
    let store = scratch_labeled("boot_log_head_lines");
    let mask = Mask::of_process(&store, &[], &CommandLine::default());
    let kernel = store.join("lv2_kernel.self");
    let census = Subject {
        id: Some("lv2-kernel".to_string()),
        title: Some(format!("none, the LV2 kernel {}", kernel.display())),
        firmware: Some("4.93".to_string()),
        paths: Vec::new(),
    };
    let rows = [
        (census, "none, the LV2 kernel <vfs>/lv2_kernel.self", "4.93"),
        (Subject::default(), "unknown", "unknown"),
    ];
    let date = UNIX_EPOCH + Duration::from_millis(1_798_200_386_007);
    let args = [Path::new("cellgov"), Path::new("dev"), &kernel];
    let program = Program {
        build: Build {
            version: "1.2.3",
            commit: "3f2a91c7e",
            changed: "no",
            ..Build::default()
        },
        command: CommandLine {
            args: args.map(|arg| arg.display().to_string()).to_vec(),
            ..CommandLine::default()
        },
    };
    let threads = std::thread::available_parallelism().expect("a thread count");
    let (system, processor) = (std::env::consts::OS, std::env::consts::ARCH);
    let host = format!("host      {system} {processor}, {threads} threads");
    for (subject, title, firmware) in rows {
        assert_eq!(
            lines(&mask, date, &program, &subject),
            [
                "CellGov log, format 3",
                "version   1.2.3, commit 3f2a91c7e, release",
                "started   2026-12-25T12:06:26.007Z",
                &host,
                "command   cellgov dev <vfs>/lv2_kernel.self",
                &format!("title     {title}"),
                &format!("firmware  {firmware}"),
                "---",
            ]
        );
    }
    assert_eq!(
        host_text(None),
        format!("{system} {processor}, unknown threads")
    );
}
