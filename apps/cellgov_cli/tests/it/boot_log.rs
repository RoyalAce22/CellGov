//! The log of a boot from a synthetic store. Its executable fails ELF
//! parsing after the boot starts its log, or runs up to the step cap.

use std::path::{Path, PathBuf};

use super::boot_firmware_floor_warning::{Store, FIRMWARE, TITLE_ID};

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
    for line in stderr.lines().chain(stdout.lines()) {
        let line = masked(line, &store.root, "<vfs>");
        assert!(
            report.lines().any(|l| l == line),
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
