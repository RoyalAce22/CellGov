//! The log of a boot from a synthetic store. Its executable fails ELF
//! parsing after the boot starts its log, or runs up to the step cap.

use std::path::{Path, PathBuf};

use super::boot_firmware_floor_warning::{Store, FIRMWARE, TITLE_ID};

#[path = "../common/boot_log_messages.rs"]
mod boot_log_messages;
use boot_log_messages::messages;

/// The executable of the title, below the store.
const EBOOT: &str = "dev_hdd0/game/TEST00000/USRDIR/EBOOT.BIN";

/// A store whose executable has the ELF magic and nothing else, so that the
/// boot starts and then refuses it.
fn store(label: &str) -> Store {
    let store = Store::new(label, None);
    std::fs::write(store.root.join(EBOOT), b"\x7fELF").expect("write the executable");
    store
}

/// A PPU executable with one instruction, a branch to itself.
fn endless_loop() -> Vec<u8> {
    const HEADERS: usize = 64 + 2 * 56;
    const TEXT: u64 = 0x1_0000;
    // [PPC-Book1 p:24 s:2.4.1] `b .`: opcode 18 with a displacement of 0.
    let code = 0x4800_0000u32.to_be_bytes();
    let mut elf = vec![0u8; HEADERS];
    let mut put = |at: usize, bytes: &[u8]| elf[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"\x7fELF\x02\x02\x01");
    put(18, &21u16.to_be_bytes()); // e_machine: EM_PPC64
    put(24, &TEXT.to_be_bytes()); // e_entry
    put(32, &64u64.to_be_bytes()); // e_phoff
    put(54, &56u16.to_be_bytes()); // e_phentsize
    put(56, &2u16.to_be_bytes()); // e_phnum
    put(64, &1u32.to_be_bytes()); // p_type: PT_LOAD
    put(68, &5u32.to_be_bytes()); // p_flags: PF_R | PF_X
    put(72, &(HEADERS as u64).to_be_bytes()); // p_offset
    put(80, &TEXT.to_be_bytes()); // p_vaddr
    put(96, &4u64.to_be_bytes()); // p_filesz
    put(104, &4u64.to_be_bytes()); // p_memsz
    put(120, &0x6000_0002u32.to_be_bytes()); // PT_PRX_PARAM with no body: no imports
    elf.extend(code);
    elf
}

/// `line` with `label` in place of `directory`, as the log spells the path.
fn masked(line: &str, directory: &Path, label: &str) -> String {
    let directory = directory.display().to_string();
    let words: Vec<String> = line
        .replace(&directory, label)
        .replace(&directory.replace('\\', "/"), label)
        .split(' ')
        .map(|word| match word.contains(label) {
            true => word.replace('\\', "/"),
            false => word.to_string(),
        })
        .collect();
    words.join(" ")
}

/// The entries of `dir`, sorted.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    entries
}

#[test]
fn a_boot_logs_its_lines_beside_the_vfs_root_and_the_next_boot_keeps_them() {
    let store = store("boot_log_runs");
    let log = store.root.join("log");

    let (code, stdout, stderr) = store.boot_with(&["--no-log"]);
    assert!(!log.exists(), "--no-log writes no log");

    let logged = store.boot_with(&[]);
    assert_eq!(logged, (code, stdout.clone(), stderr.clone()));
    let first = entries(&log).pop().expect("the run of the first boot");
    let files = [first.join("CellGov.log"), first.join("TTY.log")];
    assert_eq!(entries(&first), files);
    let report = std::fs::read_to_string(&files[0]).expect("read the report");
    let command = report.lines().nth(2).expect("a command line");
    assert!(command.contains(" boot run --title-manifest "), "{report}");
    let messages = messages(&report, 3);
    for line in stderr.lines().chain(stdout.lines()) {
        let line = masked(line, &store.root, "<vfs>");
        assert!(
            messages.iter().any(|(_, text)| *text == line),
            "no line {line:?}:\n{report}"
        );
    }
    assert!(
        report.contains(TITLE_ID) && report.contains(FIRMWARE),
        "{report}"
    );

    // A muted boot logs too.
    let (quiet_code, _, _) = store.boot_with(&["--quiet"]);
    assert_eq!(quiet_code, code);
    let runs = entries(&log);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0], first);
    let kept = std::fs::read_to_string(&files[0]).expect("read the first report again");
    assert_eq!(kept, report);
}

/// The level and the start of each message that a log must have one time.
type Levels<'a> = &'a [(&'a str, &'a str)];

/// The name of a case, its executable, its flags, its exit code and its levels.
type LevelRow<'a> = (&'a str, &'a [u8], &'a [&'a str], i32, Levels<'a>);

#[test]
fn a_log_gives_each_message_its_level_and_the_streams_stay_the_same() {
    // Primary opcode 0 is no instruction of the PPU.
    let mut fault = endless_loop();
    let code = fault.len() - 4;
    fault[code..].fill(0);
    let traced = [
        "--trace",
        "--dump-mem-boot",
        "10000",
        "--profile",
        "--budget",
        "1",
    ];
    let rows: [LevelRow<'_>; 3] = [
        (
            "an executable that the boot refuses",
            b"\x7fELF",
            &[],
            1,
            &[
                ("INFO", "BENCH_BOOT_INPUTS_RESOLVED: "),
                ("WARN", "warning: base declares system version "),
                ("INFO", "boot run: title = "),
                ("ERROR", "boot run: failed to parse ELF"),
            ],
        ),
        (
            "a boot with diagnostics",
            &endless_loop(),
            &traced,
            11,
            &[
                ("INFO", "steps: 1"),
                ("INFO", "outcome: "),
                ("DEBUG", "mem[0x10000]"),
                ("DEBUG", "startup timing:\n  file read"),
                ("DEBUG", "[cellgov] hle-return-watch active: "),
                ("DEBUG", "[cellgov] store-watch active: "),
                ("DEBUG", "[cellgov] value-sample active: "),
                ("TRACE", "[   1] u0 PC=0x00010000"),
            ],
        ),
        (
            "a fault",
            &fault,
            &["--budget", "1"],
            10,
            &[("INFO", "steps: "), ("ERROR", "outcome: ")],
        ),
    ];
    let store = Store::new("boot_log_levels", Some("03.4000"));
    let capture = |name: &str| store.root.join(name);
    let (returns, stores, samples) = (capture("returns"), capture("stores"), capture("samples"));
    for (row, eboot, flags, code, expected) in rows {
        std::fs::write(store.root.join(EBOOT), eboot).expect("write the executable");
        // The synthetic firmware has no module. Without it, the boot has no
        // firmware to compare with the declared version.
        let without = [
            ("CELLGOV_NO_FIRMWARE_DIR", Path::new("1")),
            ("CELLGOV_HLE_RETURN_WATCH_PCS", Path::new("10000=entry")),
            ("CELLGOV_HLE_RETURN_WATCH_PATH", returns.as_path()),
            ("CELLGOV_STORE_WATCH", Path::new("10000:4")),
            ("CELLGOV_STORE_WATCH_PATH", stores.as_path()),
            ("CELLGOV_VALUE_SAMPLE", Path::new("10000:4")),
            ("CELLGOV_VALUE_SAMPLE_PATH", samples.as_path()),
        ];
        let variables = if code == 1 { &[][..] } else { &without[..] };
        let boot = |flags: &[&str]| store.boot_in(flags, variables);
        let (logged_code, stdout, stderr) = boot(flags);
        assert_eq!(logged_code, code, "{row}: {stderr}");
        // `--profile` prints host times.
        if !flags.contains(&"--profile") {
            let unlogged = boot(&[flags, &["--no-log"]].concat());
            assert_eq!((logged_code, stdout, stderr), unlogged, "{row}");
        }

        let run = entries(&store.root.join("log")).pop().expect("a run");
        let report = std::fs::read_to_string(run.join("CellGov.log")).expect("read the report");
        let messages = messages(&report, 3);
        for (level, start) in expected {
            let found: Vec<&str> = messages
                .iter()
                .filter(|(_, text)| text.starts_with(start))
                .map(|(level, _)| level.as_str())
                .collect();
            assert_eq!(found, [*level], "{row}: {start:?}:\n{report}");
        }
        let errors = messages.iter().filter(|(level, _)| level == "ERROR");
        let expected = expected.iter().filter(|(level, _)| *level == "ERROR");
        assert_eq!(errors.count(), expected.count(), "{row}:\n{report}");
    }
}

#[test]
fn a_log_names_no_home_directory_and_no_console_while_the_terminal_names_both() {
    const USER: &str = "Ada Example";
    const MAC: &str = "02:11:22:33:44:AB";
    let store = Store::below("boot_log_private", &format!("{USER}/store"), None);
    let home = store.root.parent().expect("the home directory");
    std::fs::write(store.root.join(EBOOT), endless_loop()).expect("write the executable");
    let below = |name: &str| home.join(name).display().to_string();
    let (observation, trace) = (below("seen.json"), below("run.state"));
    let refused = below("no folder/run.state");
    let identity = format!("132,8,{MAC}");
    let long = format!("--console-identity={identity}");
    let saves = ["--save-observation", &observation, "--save-state-trace"];
    let set = "--console-identity <console-identity>";
    let rows: [(&str, Vec<&str>, i32, Vec<&str>); 3] = [
        (
            "both files saved, and an identity",
            [&saves[..], &[&trace, "--console-identity", &identity]].concat(),
            11,
            vec![
                set,
                "bytes to <home>/seen.json",
                "override console_identity=<console-identity>",
                r#""console_identity":"<console-identity>""#,
            ],
        ),
        (
            "an error that names a path",
            [&saves[..], &[&refused]].concat(),
            1,
            vec!["failed to write <home>/no folder/run.state ("],
        ),
        (
            "the other form of the flag",
            vec![&long],
            11,
            vec!["--console-identity=<console-identity>"],
        ),
    ];
    // The synthetic firmware has no module, and a run needs none.
    let variables = [
        ("HOME", home),
        ("USERPROFILE", home),
        ("CELLGOV_NO_FIRMWARE_DIR", Path::new("1")),
    ];
    let log = store.root.join("log");
    for (row, flags, code, shown) in rows {
        let flags = [&flags[..], &["--budget", "1"]].concat();
        let unlogged = store.boot_in(&[&flags[..], &["--no-log"]].concat(), &variables);
        let logged = store.boot_in(&flags, &variables);
        assert_eq!(logged, unlogged, "{row}");
        let (logged_code, stdout, stderr) = logged;
        assert_eq!(logged_code, code, "{row}: {stderr}");
        assert!(
            format!("{stdout}{stderr}").contains(USER),
            "{row}: {stderr}"
        );

        let run = entries(&log).pop().expect("the run of the boot");
        let report = std::fs::read_to_string(run.join("CellGov.log")).expect("read the report");
        let lower = report.to_lowercase();
        for hidden in [USER, MAC, "132,8", "0x84,0x8"] {
            assert!(!lower.contains(&hidden.to_lowercase()), "{row}: {report}");
        }
        for text in shown {
            assert!(report.contains(text), "{row}: no {text:?}:\n{report}");
        }
    }
}

#[test]
fn a_log_folder_that_the_host_refuses_gives_a_warning_and_the_same_outcome() {
    let store = store("boot_log_refused_folder");
    let (code, stdout, stderr) = store.boot_with(&["--no-log"]);
    std::fs::write(store.root.join("log"), "a file").expect("write a file");
    let (refused_code, refused_stdout, refused_stderr) = store.boot_with(&[]);
    assert_eq!((refused_code, refused_stdout), (code, stdout));
    let (warnings, rest): (Vec<&str>, Vec<&str>) = refused_stderr
        .lines()
        .partition(|line| line.starts_with("boot log: "));
    assert_eq!(warnings.len(), 1, "{refused_stderr}");
    assert_eq!(rest, stderr.lines().collect::<Vec<_>>());
}
