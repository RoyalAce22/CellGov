//! The log of a boot from a synthetic store. Its executable fails ELF
//! parsing after the boot starts its log, runs up to the step cap, faults, or
//! prints and ends its process.
//!
//! The test that sends Ctrl-C to a boot is Unix only. To send it to one
//! process, Windows needs a call that the workspace lint on `unsafe` refuses.

use std::path::{Path, PathBuf};

use cellgov_ps3_abi::hw::address_space::{PS3_RSX_IOMAP_BASE, PS3_RSX_IOMAP_SIZE};
use cellgov_ps3_abi::lv2::syscall;
use cellgov_testkit::paths::workspace_root;

use super::boot_firmware_floor_warning::{Store, FIRMWARE, TITLE_ID};

#[path = "../common/boot_log_messages.rs"]
mod boot_log_messages;
use boot_log_messages::{head, messages, run_folders, take_end, take_guest_prints};

/// The most records of a `CellGov.log`, so that a person can read all of it.
const MOST_RECORDS: usize = 40;

/// The executable of the title, below the store.
const EBOOT: &str = "dev_hdd0/game/TEST00000/USRDIR/EBOOT.BIN";

/// A store whose executable has the ELF magic and nothing else, so that the
/// boot starts and then refuses it.
fn store(label: &str) -> Store {
    let store = Store::new(label, None);
    std::fs::write(store.root.join(EBOOT), b"\x7fELF").expect("write the executable");
    store
}

/// Where [`program`] loads its code.
const TEXT: u32 = 0x1_0000;

/// A PPU executable with one instruction, a branch to itself.
fn endless_loop() -> Vec<u8> {
    // [PPC-Book1 p:24 s:2.4.1] `b .`: opcode 18 with a displacement of 0.
    program(&[0x4800_0000], b"")
}

/// The code of the system call `number` with `arguments` from r3 on.
fn system_call(number: u64, arguments: &[u32]) -> Vec<u32> {
    let mut code = Vec::new();
    for (register, argument) in (3..).zip(arguments) {
        // [PPC-Book1 p:51 s:3.3.8] addis D-form: OPCD 15, RT, RA, SI.
        code.push(15 << 26 | register << 21 | argument >> 16);
        // [PPC-Book1 p:66 s:3.3.11] ori D-form: OPCD 24, RS, RA, UI.
        code.push(24 << 26 | register << 21 | register << 16 | argument & 0xffff);
    }
    // [PPC-Book1 p:51 s:3.3.8] addi D-form: OPCD 14, RT, RA, SI.
    code.push(14 << 26 | 11 << 21 | u32::try_from(number).expect("a small number"));
    // [PPC-Book1 p:26 s:2.4.2] sc SC-form: OPCD 17, LEV 0, and bit 30 set.
    code.push(0x4400_0002);
    code
}

/// A PPU executable that runs `code` from its first word. `data` follows the
/// code in one writable segment, and the descriptor of the entry follows both.
fn program(code: &[u32], data: &[u8]) -> Vec<u8> {
    const HEADERS: usize = 64 + 2 * 56;
    let mut body: Vec<u8> = code.iter().flat_map(|word| word.to_be_bytes()).collect();
    body.extend(data);
    body.resize(body.len().next_multiple_of(4), 0);
    let entry = u64::from(TEXT) + body.len() as u64;
    // The address of the code, and no TOC.
    body.extend([TEXT.to_be_bytes(), [0; 4]].concat());
    let mut elf = vec![0u8; HEADERS];
    let mut put = |at: usize, bytes: &[u8]| elf[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"\x7fELF\x02\x02\x01");
    put(18, &21u16.to_be_bytes()); // e_machine: EM_PPC64
    put(24, &entry.to_be_bytes()); // e_entry
    put(32, &64u64.to_be_bytes()); // e_phoff
    put(54, &56u16.to_be_bytes()); // e_phentsize
    put(56, &2u16.to_be_bytes()); // e_phnum
    put(64, &1u32.to_be_bytes()); // p_type: PT_LOAD
    put(68, &7u32.to_be_bytes()); // p_flags: PF_R | PF_W | PF_X
    put(72, &(HEADERS as u64).to_be_bytes()); // p_offset
    put(80, &u64::from(TEXT).to_be_bytes()); // p_vaddr
    put(96, &(body.len() as u64).to_be_bytes()); // p_filesz
    put(104, &(body.len() as u64).to_be_bytes()); // p_memsz
    put(120, &0x6000_0002u32.to_be_bytes()); // PT_PRX_PARAM with no body: no imports
    elf.extend(body);
    elf
}

/// The guest's text that [`printer`] prints: two writes before its refused
/// write, and one after it.
const PRINTED: [&[u8]; 3] = [b"one\n", b"two\n\0", b"three"];

/// A PPU executable that prints [`PRINTED`] and then ends its process with
/// code 0. Before the last part, it makes a write from unmapped memory.
fn printer() -> Vec<u8> {
    const UNMAPPED: u32 = 0x7fff_0000;
    let data = [&PRINTED.concat()[..], &[0; 4]].concat();
    let code = |data_at: u32| {
        let length = |part: usize| PRINTED[part].len() as u32;
        let count_at = data_at + data.len() as u32 - 4;
        let writes = [
            (data_at, length(0)),
            (data_at + length(0), length(1)),
            (UNMAPPED, 8),
            (data_at + length(0) + length(1), length(2)),
        ];
        let mut code = Vec::new();
        for (buffer, bytes) in writes {
            code.extend(system_call(
                syscall::TTY_WRITE,
                &[0, buffer, bytes, count_at],
            ));
        }
        code.extend(system_call(syscall::PROCESS_EXIT, &[0]));
        code
    };
    let bytes = 4 * code(TEXT).len() as u32;
    program(&code(TEXT + bytes), &data)
}

/// A PPU executable that writes text, calls the HLE function 0, and then makes
/// a hypercall. Only the first 4 bytes of the text are in memory.
fn caller_of_each_kind() -> Vec<u8> {
    // No memory of a boot follows this region.
    let end = PS3_RSX_IOMAP_BASE + PS3_RSX_IOMAP_SIZE as u64;
    let last_word = u32::try_from(end - 4).expect("a 32-bit address");
    let mut code = system_call(syscall::TTY_WRITE, &[0, last_word, 8, 0]);
    code.extend([
        // [PPC-Book1 p:51 s:3.3.8] addis D-form: r11 = 1 << 16.
        0x3d60_0001,
        // [PPC-Book1 p:26 s:2.4.2] sc SC-form: LEV 0.
        0x4400_0002,
        // [PPC-Book1 p:26 s:2.4.2] sc SC-form: LEV 1.
        0x4400_0022,
    ]);
    program(&code, b"")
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
    assert!(stderr.contains("boot run: parse ELF: "), "{stderr}");

    let logged = store.boot_with(&[]);
    assert_eq!(logged, (code, stdout.clone(), stderr.clone()));
    let named = || -> PathBuf {
        let name = std::fs::read_to_string(log.join("latest.txt")).expect("read the pointer");
        log.join(name.strip_suffix('\n').expect("one line"))
    };
    let first = named();
    let files = ["CellGov.log", "TTY.log", "debug.log"].map(|name| first.join(name));
    assert_eq!(entries(&first), files);
    let report = std::fs::read_to_string(&files[2]).expect("read the report");
    let messages = messages(&report);
    for line in stderr.lines().chain(stdout.lines()) {
        let line = masked(line, &store.root, "<vfs>");
        assert!(
            messages.iter().any(|(_, text)| *text == line),
            "no line {line:?}:\n{report}"
        );
    }

    // A muted boot logs too.
    let (quiet_code, _, _) = store.boot_with(&["--quiet"]);
    assert_eq!(quiet_code, code);
    let second = named();
    assert!(second > first, "{second:?}");
    assert_eq!(entries(&log), [first, second, log.join("latest.txt")]);
    let kept = std::fs::read_to_string(&files[2]).expect("read the first report again");
    assert_eq!(kept, report);
}

/// The variables of a boot's environment.
type Variables<'a> = &'a [(&'a str, &'a Path)];

/// The name of a case, a change of the store before its boot, and its flags
/// and variables. Then the flags as the log has them, the title's ID and
/// version, and the firmware.
type HeadRow<'a> = (
    &'a str,
    fn(&Path),
    &'a [&'a str],
    Variables<'a>,
    &'a str,
    &'a str,
    &'a str,
);

fn remove_title_record(root: &Path) {
    let records = root.join(".cellgov/installs/titles").join(TITLE_ID);
    std::fs::remove_dir_all(records).expect("remove the record");
}

/// Writes a manifest with no title ID in `directory`, for an executable in
/// `source` below it. The loader takes the name of `directory` as the ID.
fn write_manifest_with_no_id(directory: &Path, source: &str) {
    let manifest = format!(
        "[title]\n\
         short_name = \"beside-fixture\"\n\
         display_name = \"Firmware floor fixture\"\n\
         eboot_candidates = [\"EBOOT.BIN\"]\n\
         year = 2007\n\
         developer = \"test-developer\"\n\
         engine = \"test-engine\"\n\
         distribution = \"microtest\"\n\n\
         [source]\n\
         kind = \"manifest-relative\"\n\
         path = \"{source}\"\n\n\
         [checkpoint]\n\
         kind = \"process-exit\"\n\n\
         [content]\n\
         files = [{{ guest_path = \"/app_home/copy.bin\", host_path = \"EBOOT.BIN\" }}]\n"
    );
    std::fs::write(directory.join("title.toml"), manifest).expect("write the manifest");
}

/// Replaces the manifest in `root` with one that has no title ID.
fn build_title_beside_manifest(root: &Path) {
    write_manifest_with_no_id(root, "dev_hdd0/game/TEST00000/USRDIR");
}

#[test]
fn a_head_names_the_build_the_kind_of_host_and_the_boot_and_not_whose_host_it_is() {
    let store = Store::below("boot_log_head", "example-user", None);
    std::fs::write(store.root.join(EBOOT), b"\x7fELF").expect("write the executable");
    let raw = store.root.join("raw firmware");
    std::fs::create_dir(&raw).expect("create the raw firmware");
    let raw = raw.display().to_string();
    let none = [("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))];
    let recorded = format!("{TITLE_ID} 01.00");
    let unrecorded = format!("{TITLE_ID} version unknown");
    let rows: [HeadRow<'_>; 4] = [
        (
            "firmware of the store",
            |_| {},
            &[],
            &[],
            "",
            &recorded,
            FIRMWARE,
        ),
        (
            "firmware with no record",
            |_| {},
            &["--firmware-dir", &raw],
            &[],
            "--firmware-dir <vfs>/raw firmware ",
            &recorded,
            "unknown",
        ),
        (
            "no firmware, and a title with no record",
            remove_title_record,
            &[],
            &none,
            "",
            &unrecorded,
            "none",
        ),
        (
            "a title beside its manifest, in a directory with the name of a user",
            build_title_beside_manifest,
            &[],
            &[],
            "",
            "beside-fixture version unknown",
            FIRMWARE,
        ),
    ];
    let threads = std::thread::available_parallelism().expect("a thread count");
    for (index, (row, change, flags, variables, shown, id, firmware)) in
        rows.into_iter().enumerate()
    {
        change(&store.root);
        let (_, _, stderr) = store.boot_in(flags, variables);
        let mut runs = run_folders(&store.root.join("log"));
        assert_eq!(runs.len(), index + 1, "{row}: {stderr}");
        let run = runs.pop().expect("the run of the boot");
        let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
        let [build, started, host, command, title, logged_firmware] = head(&report);

        let build_start = concat!(env!("CARGO_PKG_VERSION"), ", commit ");
        let profile = if cfg!(debug_assertions) {
            ", debug"
        } else {
            ", release"
        };
        let feature = if cfg!(feature = "decrypt") {
            ", decrypt"
        } else {
            ""
        };
        let source = build
            .strip_prefix(build_start)
            .and_then(|rest| rest.strip_suffix(feature))
            .and_then(|rest| rest.strip_suffix(profile))
            .unwrap_or_else(|| panic!("{row}: {build}"));
        let (commit, changed) = source.split_once(", ").unwrap_or((source, ""));
        let is_hash = commit.len() >= 9 && commit.chars().all(|c| c.is_ascii_hexdigit());
        assert!(commit == "unknown" || is_hash, "{row}: {build}");
        let changes = ["", "changed files", "changed files unknown"];
        assert!(changes.contains(&changed), "{row}: {build}");

        let name = run.file_name().expect("a name").to_string_lossy();
        let (named, _) = name.rsplit_once("-p").expect("a process id");
        let start = started.replace(['-', ':'], "");
        let (short, _) = id.split_once(' ').expect("an ID and a version");
        assert_eq!(named, format!("{start}-{short}-fw{firmware}"), "{row}");
        assert_eq!((&started[10..11], &started[23..]), ("T", "Z"), "{row}");

        let (system, processor) = (std::env::consts::OS, std::env::consts::ARCH);
        assert_eq!(host, format!("{system} {processor}, {threads} threads"));
        assert_eq!(
            command,
            format!(
                "cellgov boot run {shown}--title-manifest <vfs>/title.toml --max-steps 1 \
                 --no-progress --vfs-root <vfs>/dev_hdd0"
            ),
            "{row}"
        );
        let expected = format!("{id}, Firmware floor fixture");
        assert_eq!((title, logged_firmware), (&*expected, firmware), "{row}");
    }
}

/// The level and the start of each message that a log must have one time.
type Levels<'a> = &'a [(&'a str, &'a str)];

/// The name of a case, its executable, its flags, its exit code, the outcome
/// in its last record and its levels.
type LevelRow<'a> = (&'a str, &'a [u8], &'a [&'a str], i32, &'a str, Levels<'a>);

/// Whether `text` has the calls and the PCs of a run from its first step on.
fn whole_history(text: &str) -> bool {
    text.contains("\nrecent calls:") && text.contains("\nrecent pcs:\n  unit 0: 0x100")
}

#[test]
fn a_log_gives_each_message_its_level_and_the_end_and_the_streams_stay_the_same() {
    // Primary opcode 0 is no instruction of the PPU.
    let fault = program(&[0], b"");
    let traced = [
        "--trace",
        "--dump-mem-boot",
        "10000,7fff0000,ffffffffffffffff",
        "--profile",
        "--profile-pairs",
        "--state-hash-census",
        "--prescan",
        "--budget",
        "1",
    ];
    let debug_on_stderr = [
        "boot: required_size=",
        "prescan: 2 rejected encodings:",
        "rungame_profile_shadow: ",
    ];
    let rows: [LevelRow<'_>; 6] = [
        (
            "an executable that the boot refuses",
            b"\x7fELF",
            &[],
            1,
            "error",
            &[
                ("INFO", "title    floor-fixture  TEST00000  "),
                ("DEBUG", "BENCH_BOOT_INPUTS_RESOLVED: "),
                ("WARN", "firmware: 1.00 is older than "),
                ("FATAL", "boot run: parse ELF: "),
            ],
        ),
        (
            "a boot with diagnostics",
            &endless_loop(),
            &traced,
            11,
            "step cap, 1 steps",
            &[
                ("INFO", "steps: 1"),
                ("INFO", "outcome: MAX_STEPS "),
                ("DEBUG", "mem[0x10000]"),
                ("DEBUG", "mem[0x7fff0000]: unmapped"),
                ("DEBUG", "mem[0xffffffffffffffff]: invalid address range"),
                ("DEBUG", "startup timing:\n  file read"),
                ("DEBUG", "profile:\n"),
                ("DEBUG", "unit 0: instruction frequency "),
                ("DEBUG", "unit 0: adjacent pair frequency "),
                ("DEBUG", "state-hash census:\n"),
                ("DEBUG", "rungame_profile: prepare="),
                ("DEBUG", "hle-return-watch: 1 NIDs, 1 PCs, "),
                ("DEBUG", "store-watch: "),
                ("DEBUG", "value-sample: "),
                ("DEBUG", debug_on_stderr[0]),
                ("DEBUG", debug_on_stderr[1]),
                ("DEBUG", debug_on_stderr[2]),
                ("WARN", "hle-return-watch: NID 0x000000aa not exported"),
                ("TRACE", "[   1] u0 PC=0x00010000"),
            ],
        ),
        (
            "a fault",
            &fault,
            &["--budget", "1"],
            10,
            "guest fault, 1 steps",
            &[("INFO", "steps: 1"), ("FATAL", "outcome: ")],
        ),
        (
            "a guest that ends its process",
            &printer(),
            &["--max-steps", "4096"],
            0,
            "process exit, 5 steps",
            &[
                ("INFO", "steps: 5"),
                ("INFO", "outcome: "),
                ("WARN", "tty_oob_captures_dropped: 1"),
                ("WARN", "sys_tty_write: dropped 8 bytes at 0x7fff0000: "),
                // The call names the missing part, and the warning the reason.
                ("DEBUG", "lv2: Not modelled: the text of a TTY write"),
                ("DEBUG", "lv2 host invariant break at "),
            ],
        ),
        (
            "a traced guest that calls HLE and the hypervisor",
            &caller_of_each_kind(),
            &["--trace", "--max-steps", "4096"],
            10,
            "guest fault, 3 steps",
            &[
                ("TRACE", "       -> tty (partial 4/8): "),
                ("TRACE", "       -> HLE #0: "),
                ("TRACE", "       -> hypercall 65536"),
                ("FATAL", "outcome: "),
                ("WARN", "sys_tty_write: dropped 8 bytes at "),
                ("ERROR", "lv2: Not modelled: an import with no name"),
                ("FATAL", "lv1: Not modelled: a hypercall from problem state"),
                ("INFO", "gaps:"),
            ],
        ),
        (
            "a traced guest that ends its process",
            &printer(),
            &["--trace", "--max-steps", "4096"],
            0,
            "process exit, 5 steps",
            &[
                ("TRACE", "       -> LV2 tty_write (4 bytes)"),
                ("TRACE", "       -> LV2 tty_write (oob, 0/8 readable)"),
                ("TRACE", "       -> LV2 sys_process_exit (22)"),
            ],
        ),
    ];
    let store = Store::new("boot_log_levels", Some("03.4000"));
    let capture = |name: &str| store.root.join(name);
    let (returns, stores, samples) = (capture("returns"), capture("stores"), capture("samples"));
    for (row, eboot, flags, code, outcome, expected) in rows {
        std::fs::write(store.root.join(EBOOT), eboot).expect("write the executable");
        // The synthetic firmware has no module, so a boot that runs code takes
        // no firmware. The refused boot keeps it, for the version warning.
        let without = [
            ("CELLGOV_NO_FIRMWARE_DIR", Path::new("1")),
            ("CELLGOV_HLE_RETURN_WATCH_PCS", Path::new("10000=entry")),
            ("CELLGOV_HLE_RETURN_WATCH_PATH", returns.as_path()),
            ("CELLGOV_STORE_WATCH", Path::new("10000:4")),
            ("CELLGOV_STORE_WATCH_PATH", stores.as_path()),
            ("CELLGOV_VALUE_SAMPLE", Path::new("10000:4")),
            ("CELLGOV_VALUE_SAMPLE_PATH", samples.as_path()),
            ("CELLGOV_HLE_RETURN_WATCH", Path::new("aa")),
            ("CELLGOV_BOOT_TRACE_MEM", Path::new("1")),
            // This one prints a host time, as `--profile` does.
            ("CELLGOV_RUNGAME_PROFILE", Path::new("1")),
        ];
        let variables = match (code, flags.contains(&"--profile")) {
            (1, _) => &[][..],
            (_, true) => &without[..],
            (_, false) => &without[..without.len() - 1],
        };
        let boot = |flags: &[&str]| store.boot_in(flags, variables);
        let (logged_code, stdout, stderr) = boot(flags);
        assert_eq!(logged_code, code, "{row}: {stderr}");
        let moved = |line: &str| debug_on_stderr.iter().any(|start| line.starts_with(start));
        assert!(!stdout.lines().any(moved), "{row}: {stdout}");
        // The boot that the command refuses ran no instruction.
        let ran = code != 1;
        assert_eq!(whole_history(&stdout), ran, "{row}: {stdout}");
        if flags.contains(&"--profile") {
            for start in debug_on_stderr {
                let found = stderr.lines().any(|line| line.starts_with(start));
                assert!(found, "{row}: {start:?}:\n{stderr}");
            }
        }
        // `--profile` prints host times.
        if !flags.contains(&"--profile") {
            let unlogged = boot(&[flags, &["--no-log"]].concat());
            assert_eq!((logged_code, stdout, stderr), unlogged, "{row}");
        }

        let run = run_folders(&store.root.join("log")).pop().expect("a run");
        let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
        let mut messages = messages(&report);
        let end = take_end(&mut messages);
        assert_eq!(end, format!("exit {code}, {outcome}"), "{row}:\n{report}");
        for (level, start) in expected {
            let found: Vec<&str> = messages
                .iter()
                .filter(|(_, text)| text.starts_with(start))
                .map(|(level, _)| level.as_str())
                .collect();
            assert_eq!(found, [*level], "{row}: {start:?}:\n{report}");
        }
        let stages: Vec<_> = messages
            .iter()
            .filter_map(|(level, text)| Some((level.as_str(), text.strip_prefix("stage: ")?)))
            .collect();
        let expected_stages = [
            ("INFO", "image"),
            ("INFO", "firmware modules"),
            ("INFO", "module_start"),
            ("INFO", "title at 0x10000"),
        ];
        // The boot that the command refuses stops in its first stage.
        let reached = if code == 1 { 1 } else { expected_stages.len() };
        assert_eq!(stages, expected_stages[..reached], "{row}:\n{report}");
        for failure in ["FATAL", "ERROR"] {
            let found = messages.iter().filter(|(level, _)| level == failure);
            let expected = expected.iter().filter(|(level, _)| *level == failure);
            assert_eq!(found.count(), expected.count(), "{row}:\n{report}");
        }
        let brief = std::fs::read_to_string(run.join("CellGov.log")).expect("read the brief log");
        let brief = boot_log_messages::messages(&brief);
        assert!(brief.len() <= MOST_RECORDS, "{row}:\n{brief:?}");
        for (level, text) in &brief {
            assert!(level != "DEBUG" && level != "TRACE", "{row}: {text}");
            // The history is all that has further lines.
            let further = text.split_once('\n').map(|(_, further)| further);
            let has_history = further.is_some_and(|text| text.starts_with("recent calls"));
            assert_eq!(has_history, further.is_some(), "{row}: {text}");
        }
        for (level, text) in messages.iter().chain(&brief) {
            let has_history = text.contains("\nrecent calls");
            let failed = level == "FATAL" || level == "ERROR" || text.starts_with("outcome: ");
            assert_eq!(has_history, failed && ran, "{row}: {text}");
        }
        for log in [&messages, &brief] {
            let end = log.iter().find(|(_, text)| text.starts_with("outcome: "));
            let whole = end.is_some_and(|(_, text)| whole_history(text));
            assert_eq!(whole, ran, "{row}: {end:?}");
        }
    }
}

#[test]
fn a_panic_of_the_command_is_in_the_log_before_the_last_record() {
    let store = Store::new("boot_log_panic", None);
    std::fs::write(store.root.join(EBOOT), endless_loop()).expect("write the executable");
    // `println!` panics on a stdout that has no reader.
    let (reader, stdout) = std::io::pipe().expect("a pipe");
    drop(reader);
    let out = store
        .command(
            &["--budget", "1"],
            &[("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))],
        )
        .stdout(stdout)
        .output()
        .expect("spawn cellgov boot run");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{stderr}");

    let run = run_folders(&store.root.join("log")).pop().expect("a run");
    let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
    let mut messages = messages(&report);
    assert_eq!(take_end(&mut messages), "exit 101, panic", "{report}");
    let (level, text) = messages.pop().expect("the panic");
    let (first, place) = text.split_once("\n  at ").expect("a place");
    let message = first.strip_prefix("panic: thread 'main': ");
    let message = message.unwrap_or_else(|| panic!("{report}"));
    assert_eq!(level, "FATAL", "{report}");
    assert!(stderr.contains(message), "{message:?}: {stderr}");
    assert!(place.contains(".rs:"), "{report}");
}

/// `command` in a process that starts with SIGINT ignored. A shell script
/// starts its background commands so.
#[cfg(unix)]
fn with_interrupt_ignored(command: &std::process::Command) -> std::process::Command {
    let mut shell = std::process::Command::new("sh");
    shell
        .args(["-c", "trap '' INT; exec \"$0\" \"$@\""])
        .arg(command.get_program())
        .args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    if let Some(directory) = command.get_current_dir() {
        shell.current_dir(directory);
    }
    shell
}

/// Sends SIGINT to a boot with no end of its own, after the log of the boot
/// has the stage of the title. A boot has no history before its first step.
/// Returns the status of a boot that ends within `limit` after the signal, and
/// the log. It kills a boot that continues.
#[cfg(unix)]
fn interrupt_a_boot(
    ignored: bool,
    limit: std::time::Duration,
) -> (Option<std::process::ExitStatus>, String) {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use sysinfo::{Pid, ProcessesToUpdate, Signal, System};

    const START_LIMIT: Duration = Duration::from_secs(8);
    const POLL: Duration = Duration::from_millis(5);

    let store = Store::new(&format!("boot_log_interrupt_{ignored}"), None);
    std::fs::write(store.root.join(EBOOT), endless_loop()).expect("write the executable");
    let log = store.root.join("log");
    let mut command = store.command(
        &["--max-steps", "1099511627776"],
        &[("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))],
    );
    if ignored {
        command = with_interrupt_ignored(&command);
    }
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn cellgov boot run");
    let start = Instant::now();
    let report = || -> String {
        let run = log.is_dir().then(|| run_folders(&log).pop()).flatten();
        run.and_then(|run| std::fs::read_to_string(run.join("debug.log")).ok())
            .unwrap_or_default()
    };
    while start.elapsed() < START_LIMIT && !report().contains(" stage: title at ") {
        std::thread::sleep(POLL);
    }
    let pid = Pid::from_u32(child.id());
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    let process = system.process(pid).expect("the boot runs");
    assert_eq!(process.kill_with(Signal::Interrupt), Some(true));
    let sent = Instant::now();
    let mut status = child.try_wait().expect("ask for the status");
    while status.is_none() && sent.elapsed() < limit {
        std::thread::sleep(POLL);
        status = child.try_wait().expect("ask for the status");
    }
    if status.is_none() {
        child.kill().expect("stop the boot");
        child.wait().expect("reap the boot");
    }
    (status, report())
}

#[cfg(unix)]
#[test]
fn ctrl_c_ends_a_boot_and_its_log_unless_the_boot_started_with_it_ignored() {
    use std::time::Duration;

    const END: Duration = Duration::from_secs(8);
    const GOES_ON: Duration = Duration::from_secs(1);

    let (status, report) = interrupt_a_boot(false, END);
    let status = status.unwrap_or_else(|| panic!("the boot did not end:\n{report}"));
    assert!(
        cellgov_terminal::interrupt::was_interrupted(status),
        "{status}:\n{report}"
    );
    let mut messages = messages(&report);
    assert_eq!(take_end(&mut messages), "Ctrl-C", "{report}");
    let (level, text) = messages.last().expect("the stop");
    assert_eq!(level, "INFO", "{report}");
    assert!(
        text.starts_with("run: stopped by Ctrl-C\nrecent calls"),
        "{report}"
    );

    let (status, report) = interrupt_a_boot(true, GOES_ON);
    assert_eq!(status, None, "{report}");
    assert!(report.contains(" stage: title at "), "{report}");
    assert!(!report.contains("run: ended"), "{report}");
}

#[test]
fn a_log_says_between_which_messages_the_guest_printed_and_where_its_bytes_are() {
    let store = Store::new("boot_log_guest_prints", None);
    std::fs::write(store.root.join(EBOOT), printer()).expect("write the executable");
    let raw = store.root.join("guest.bin");
    let guest_output = raw.display().to_string();
    let (code, stdout, stderr) = store.boot_in(
        &["--max-steps", "4096", "--guest-output", &guest_output],
        &[("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");

    let run = run_folders(&store.root.join("log")).pop().expect("a run");
    let tty = std::fs::read(run.join("TTY.log")).expect("read the guest's text");
    assert_eq!(tty, PRINTED.concat());
    assert_eq!(std::fs::read(&raw).expect("read the raw file"), tty);

    let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
    let mut messages = messages(&report);
    let refused = "sys_tty_write: dropped ";
    let levels: Vec<&str> = messages
        .iter()
        .filter(|(_, text)| text.starts_with("guest: ") || text.starts_with(refused))
        .map(|(level, _)| level.as_str())
        .collect();
    assert_eq!(levels, ["DEBUG", "DEBUG", "WARN", "DEBUG"], "{report}");
    let parts = take_guest_prints(&mut messages, &tty);
    assert_eq!(parts, PRINTED, "{report}");
}

/// A boot whose terminal output has a name that its log must not have.
struct PrivateRow<'a> {
    name: &'a str,
    /// The home directory of the boot.
    home: &'a Path,
    /// The working directory of the boot.
    from: &'a Path,
    flags: Vec<&'a str>,
    code: i32,
    /// Texts that the terminal must have.
    printed: Vec<&'a str>,
    /// Texts that the log must have.
    logged: Vec<&'a str>,
}

#[test]
fn a_log_names_no_private_directory_and_no_console_while_the_terminal_names_both() {
    const USER: &str = "Ada Example";
    const ACCOUNT: &str = "ada.account";
    const MAC: &str = "02:11:22:33:44:AB";
    let store = Store::below("boot_log_private", &format!("{USER}/store"), None);
    let home = store.root.parent().expect("the home directory");
    std::fs::write(store.root.join(EBOOT), endless_loop()).expect("write the executable");
    let below = |name: &str| home.join(name).display().to_string();
    let above = home.parent().expect("the parent of the home directory");
    let (observation, trace) = (below(&format!("{ACCOUNT}.json")), below("run.state"));
    std::fs::create_dir(home.join("games a=b")).expect("create the directory");
    let in_field = below("games a=b/seen.json");
    let around = store.root.join("..");
    let named_file = below(&format!("{USER}.json"));
    let refused = below("no folder/run.state");
    let identity = format!("132,8,{MAC}");
    let long = format!("--console-identity={identity}");
    let saves = ["--save-observation", &observation, "--save-state-trace"];
    let set = "--console-identity <console-identity>";
    let named = "console_identity=0x84,0x8,02:11:22:33:44:ab";
    // Primary opcode 0 is no instruction of the PPU, so the title faults.
    write_manifest_with_no_id(home, ".");
    std::fs::write(home.join("EBOOT.BIN"), program(&[0], b"")).expect("write the title");
    let manifest = below("title.toml");
    let beside = vec!["--title-manifest", &manifest];
    let relative_manifest = format!("{USER}/title.toml");
    let banner = format!("title    beside-fixture  {USER}  Firmware floor fixture\n");
    let logged_banner = "title    beside-fixture  beside-fixture  Firmware floor fixture\n";
    // A title below `home/directory`, whose manifest has `changed` in the place
    // of `text`.
    let write_title = |directory: &str, source: &str, text: &str, changed: &str| {
        let beside = home.join(directory);
        std::fs::create_dir_all(beside.join(source)).expect("create the source");
        std::fs::copy(
            home.join("EBOOT.BIN"),
            beside.join(source).join("EBOOT.BIN"),
        )
        .expect("copy the title");
        write_manifest_with_no_id(&beside, source);
        let manifest = beside.join("title.toml");
        let whole = std::fs::read_to_string(&manifest).expect("read the manifest");
        std::fs::write(&manifest, whole.replace(text, changed)).expect("change the manifest");
        manifest.display().to_string()
    };
    let content = "host_path = \"EBOOT.BIN\" }]\n";
    let source_manifest = write_title("t1", "games a=b/x", "", "");
    let changed = "host_path = \"mods a=b/no.bin\" }]\n";
    let content_manifest = write_title("t2", "x", content, changed);
    let changed = format!("{content}override_base_env = \"MODS\"\n");
    let variable_manifest = write_title("t3", "x", content, &changed);
    let mount = "[[fs.mounts]]\nprefix = \"/mods\"\nhost = \"/no/mods a=b/x\"\n";
    let mount_manifest = write_title("t4", "x", content, &format!("{content}\n{mount}"));
    let mount = "[[fs.mounts]]\nprefix = \"/mods\"\noverride_env = \"MODS\"\n";
    let variable_mount = write_title("t5", "x", content, &format!("{content}\n{mount}"));
    let executable = below("EBOOT.BIN");
    let workspace = workspace_root();
    let rows = [
        PrivateRow {
            name: "a source directory with a name that looks like a field of a line",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &source_manifest],
            code: 10,
            printed: vec!["games a=b/x/EBOOT.BIN "],
            logged: vec![
                "eboot=<path>/EBOOT.BIN ",
                "from EBOOT directories (<path>/x)",
            ],
        },
        PrivateRow {
            name: "a content file of the manifest in such a directory",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &content_manifest],
            code: 1,
            printed: vec!["mods a=b/no.bin for guest path"],
            logged: vec!["content: read <path>/no.bin for guest path"],
        },
        PrivateRow {
            name: "such a directory in a variable that the manifest names",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &variable_manifest],
            code: 1,
            printed: vec!["mods a=b"],
            logged: vec!["content: read <path>/EBOOT.BIN for guest path"],
        },
        PrivateRow {
            name: "a mount of the manifest below such a directory",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &mount_manifest],
            code: 1,
            printed: vec!["/no/mods a=b/x does not exist"],
            logged: vec![": <path>/x does not exist"],
        },
        PrivateRow {
            name: "a mount in a variable that the manifest names",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &variable_mount],
            code: 1,
            printed: vec!["/no/mods a=b/x does not exist"],
            logged: vec![": <path>/x does not exist"],
        },
        PrivateRow {
            name: "a content file beside an executable of the command line",
            home: &store.root,
            from: workspace,
            flags: vec!["--title-manifest", &content_manifest, &executable],
            code: 1,
            printed: vec!["mods a=b/no.bin for guest path"],
            logged: vec!["content: read <path>/no.bin for guest path"],
        },
        PrivateRow {
            name: "both files saved, and an identity",
            home,
            from: workspace,
            flags: [&saves[..], &[&trace, "--console-identity", &identity]].concat(),
            code: 11,
            printed: vec![USER, ACCOUNT, named],
            logged: vec![
                set,
                "bytes, <home>/<user>.json",
                "override console_identity=<console-identity>",
                r#""console_identity":"<console-identity>""#,
            ],
        },
        PrivateRow {
            name: "a home directory whose variable does not end in its name",
            home: &around,
            from: workspace,
            flags: vec!["--save-observation", &named_file],
            code: 11,
            printed: vec![USER],
            logged: vec!["bytes, <home>/<user>.json"],
        },
        PrivateRow {
            name: "an error that names a path",
            home,
            from: workspace,
            flags: [&saves[..], &[&refused]].concat(),
            code: 1,
            printed: vec![USER],
            logged: vec!["save-state-trace: write <home>/no folder/run.state ("],
        },
        PrivateRow {
            name: "the other form of the flag",
            home,
            from: workspace,
            flags: vec![&long],
            code: 11,
            printed: vec![USER, named],
            logged: vec!["--console-identity=<console-identity>"],
        },
        PrivateRow {
            name: "a title beside its manifest, in the home directory",
            home,
            from: workspace,
            flags: beside.clone(),
            code: 10,
            printed: vec![&banner],
            logged: vec![
                "--title-manifest <home>/title.toml ",
                logged_banner,
                "eboot=<home>/EBOOT.BIN ",
                "from EBOOT directories (<home>/.)",
                "FATAL outcome: ",
            ],
        },
        PrivateRow {
            name: "a relative path to that title, from above the home directory",
            home,
            from: above,
            flags: vec!["--title-manifest", &relative_manifest],
            code: 10,
            printed: vec![&banner],
            logged: vec![
                "--title-manifest <home>/title.toml ",
                logged_banner,
                "eboot=<home>/EBOOT.BIN ",
                "from EBOOT directories (<home>/.)",
                "FATAL outcome: ",
            ],
        },
        PrivateRow {
            name: "a directory with a name that looks like a field of a line",
            home: &store.root,
            from: workspace,
            flags: vec!["--save-observation", &in_field],
            code: 11,
            printed: vec!["games a=b"],
            logged: vec!["bytes, <path>/seen.json"],
        },
        PrivateRow {
            name: "a title beside its manifest, below no known directory",
            home: &store.root,
            from: workspace,
            flags: beside,
            code: 10,
            printed: vec![&banner],
            logged: vec![
                "--title-manifest <path>/title.toml ",
                logged_banner,
                "eboot=<path>/EBOOT.BIN ",
                "from EBOOT directories (<path>/.)",
                "FATAL outcome: ",
            ],
        },
    ];
    let log = store.root.join("log");
    for private in rows {
        let PrivateRow {
            name: row,
            home,
            from,
            flags,
            code,
            printed,
            logged: shown,
        } = private;
        let variables = [
            ("HOME", home),
            ("USERPROFILE", home),
            ("USERNAME", Path::new(ACCOUNT)),
            ("USER", Path::new(ACCOUNT)),
            // The store of the test is below the temporary directory.
            ("TMP", store.root.as_path()),
            ("TMPDIR", store.root.as_path()),
            // The synthetic firmware has no module, and a run needs none.
            ("CELLGOV_NO_FIRMWARE_DIR", Path::new("1")),
            ("MODS", Path::new("/no/mods a=b/x")),
        ];
        let flags = [&flags[..], &["--budget", "1"]].concat();
        let boot = |flags: &[&str]| store.boot_from(from, flags, &variables);
        let unlogged = boot(&[&flags[..], &["--no-log"]].concat());
        let logged = boot(&flags);
        assert_eq!(logged, unlogged, "{row}");
        let (logged_code, stdout, stderr) = logged;
        assert_eq!(logged_code, code, "{row}: {stderr}");
        let terminal = format!("{stdout}{stderr}").replace("\r\n", "\n");
        for text in printed {
            assert!(terminal.contains(text), "{row}: no {text:?}:\n{terminal}");
        }

        let run = run_folders(&log).pop().expect("the run of the boot");
        let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
        let lower = report.to_lowercase();
        for hidden in [USER, ACCOUNT, MAC, "132,8", "0x84,0x8", " a=b"] {
            assert!(!lower.contains(&hidden.to_lowercase()), "{row}: {report}");
        }
        for text in shown {
            assert!(report.contains(text), "{row}: no {text:?}:\n{report}");
        }
    }
}

/// The bytes of each file in `run`.
fn files(run: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let read = |path: PathBuf| {
        let bytes = std::fs::read(&path).expect("read a file");
        (path, bytes)
    };
    entries(run).into_iter().map(read).collect()
}

/// Runs `log share` on the store with `arguments`.
fn share(store: &Store, arguments: &[&std::ffi::OsStr]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(["log", "share"])
        .args(arguments)
        .arg("--vfs-root")
        .arg(store.root.join("dev_hdd0"))
        .env_remove("CELLGOV_PS3_VFS_ROOT")
        .envs(["USERNAME", "USER", "LOGNAME"].map(|name| (name, "no-such-user")))
        .envs(["HOME", "USERPROFILE"].map(|name| (name, store.root.join("no-such-user"))))
        .output()
        .expect("spawn cellgov log share");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    let code = out.status.code().expect("an exit code");
    (code, text(&out.stdout), text(&out.stderr))
}

#[test]
fn a_shared_copy_has_no_identifier_and_no_dump_of_the_guest_and_the_run_stays_the_same() {
    // Invented identifiers.
    const PSID: &str = "7A6B5C4D3E2F1A0B9C8D7E6F5A4B3C2D";
    const MAC: &str = "02:11:22:33:44:AB";
    let printed = format!("{PSID}\n\x1b[31mPSID {PSID}\x1b[0m\nat {MAC}, ready\n");
    let data = [printed.as_bytes(), &[0; 4]].concat();
    let ends = [
        ("a fault", vec![0], 10),
        ("an exit", system_call(syscall::PROCESS_EXIT, &[0]), 0),
    ];
    let store = Store::new("boot_log_share", None);
    for (row, end, code) in ends {
        let program_at = |data_at: u32| {
            let length = printed.len() as u32;
            let arguments = [0, data_at, length, data_at + length];
            [system_call(syscall::TTY_WRITE, &arguments), end.clone()].concat()
        };
        let data_at = TEXT + 4 * program_at(TEXT).len() as u32;
        let eboot = program(&program_at(data_at), &data);
        std::fs::write(store.root.join(EBOOT), eboot).expect("write the executable");
        let address = format!("0x{data_at:x}");
        let range = format!("{address}:20");
        let flags = [
            "--trace",
            "--prescan",
            "--max-steps",
            "4096",
            "--dump-mem-boot",
            &address,
            "--dump-mem-fault",
            &range,
        ];
        let (boot_code, _, stderr) =
            store.boot_in(&flags, &[("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))]);
        assert_eq!(boot_code, code, "{row}: {stderr}");
        let run = run_folders(&store.root.join("log")).pop().expect("a run");
        let before = files(&run);
        let report = std::fs::read_to_string(run.join("debug.log")).expect("read the report");
        // The word of a system call, the first bytes of the text, and a word of
        // the text that the prescan refuses as an instruction.
        let marked = [
            "raw=<bytes 4: 0x44000002>",
            "37 41 36 42",
            "<bytes 4: 0x45324631>",
        ];
        for text in marked {
            assert!(report.contains(text), "{row}: no {text:?}:\n{report}");
        }

        let output = store.root.join(format!("{code}.txt"));
        let arguments = ["--output".as_ref(), output.as_os_str()];
        let (share_code, stdout, stderr) = share(&store, &arguments);
        assert_eq!(share_code, 0, "{row}: {stderr}");
        assert_eq!(files(&run), before, "{row}");
        let copy = std::fs::read_to_string(&output).expect("read the copy");
        for hidden in [&PSID[..8], MAC, "37 41 36 42", "44000002", "45324631"] {
            assert!(!copy.contains(hidden), "{row}: {hidden:?}:\n{copy}");
        }
        assert!(
            !copy.contains(|c: char| c.is_control() && c != '\n'),
            "{row}: {copy}"
        );
        let dumps = copy.matches("<bytes ").count();
        assert_eq!(copy.matches(": left out>").count(), dumps, "{row}:\n{copy}");
        let (_, guest) = copy.split_once("guest's text\n").expect("the guest's text");
        let expected =
            "         0 | <hex>\n        33 |  PSID <id> \n        80 | at <mac>, ready\n";
        assert_eq!(guest, expected, "{row}");
        for kept in ["masked    <mac> (1)", "left out  dumps of guest memory ("] {
            assert!(
                copy.contains(kept) && stdout.contains(kept),
                "{row}: {stdout}"
            );
        }
        // The store has no home directory.
        for told in ["no filter finds everything", "the name of a user of the"] {
            assert!(stderr.contains(told), "{row}: {stderr}");
        }
        if code == 10 {
            assert!(copy.contains(&format!("r4 =0x{data_at:016x}")), "{copy}");
        }
    }

    // `log share` keeps each file that exists, and the run's own logs are such
    // files.
    let run = run_folders(&store.root.join("log")).pop().expect("a run");
    let before = files(&run);
    let (name, log) = (run.file_name().expect("a name"), run.join("TTY.log"));
    let (code, _, stderr) = share(&store, &[name, "--output".as_ref(), log.as_os_str()]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("TTY.log exists already"), "{stderr}");
    assert_eq!(files(&run), before);

    // A copy does not take the place of a compressed log.
    let packed = store.root.join("packed.log");
    std::fs::write(store.root.join("packed.log.gz"), "a log").expect("write a file");
    let (code, _, stderr) = share(&store, &["--output".as_ref(), packed.as_os_str()]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("packed.log.gz exists already"), "{stderr}");
    assert!(!packed.exists());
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
