use std::path::Path;
use std::time::UNIX_EPOCH;

use cellgov_testkit::scratch::scratch_labeled;

use super::*;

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
    let run = scratch_labeled("boot_log_head_lines");
    let folders = Folders::of_run(&run);
    let kernel = run.join("lv2_kernel.self");
    let census = Subject {
        id: Some("lv2-kernel".to_string()),
        title: Some(format!("none, the LV2 kernel {}", kernel.display())),
        firmware: Some("4.93".to_string()),
    };
    let shown = Path::new(".").join("lv2_kernel.self");
    let shown = shown.display();
    let title = format!("none, the LV2 kernel {shown}");
    let rows = [
        (census, title.as_str(), "4.93"),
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
        args: args.map(|arg| arg.display().to_string()).to_vec(),
    };
    let threads = std::thread::available_parallelism().expect("a thread count");
    let (system, processor) = (std::env::consts::OS, std::env::consts::ARCH);
    let host = format!("host      {system} {processor}, {threads} threads");
    for (subject, title, firmware) in rows {
        let mut head = Head::new(&folders, date, &program, &subject);
        assert_eq!(
            head.text.lines().collect::<Vec<_>>(),
            [
                "CellGov log, format 6",
                "version   1.2.3, commit 3f2a91c7e, release",
                "started   2026-12-25T12:06:26.007Z",
                "duration  not ended       ",
                &host,
                &format!("command   cellgov dev {shown}"),
                &format!("title     {title}"),
                &format!("firmware  {firmware}"),
                "---",
            ]
        );
        // The end of the run writes the duration over the first text.
        let duration = duration_text(Duration::from_millis(12_004));
        let at = usize::try_from(head.duration_at).expect("an offset");
        head.text.replace_range(at..at + DURATION_BYTES, &duration);
        let line = head.text.lines().nth(3);
        assert_eq!(line, Some("duration  12.0 s          "));
    }
    assert_eq!(
        host_text(None),
        format!("{system} {processor}, unknown threads")
    );
}
