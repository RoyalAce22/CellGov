//! Reproduces the committed repository read log by booting each logged
//! firmware's stored kernel from the operator-owned installed firmware, and
//! holds two boots of the 4.93 kernel, and their logs, against each other. Also
//! holds the recorded returns of that kernel's system calls against its own
//! threads, and the process of each text of a program against its process ids.
//!
//! With `CELLGOV_REGENERATE=1` set, the first test writes the re-extracted
//! table over the committed one and compares nothing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cellgov_boot::kernel::{
    run_kernel_traced, run_kernel_watched, run_kernel_with_services, CacheVolume, DiskVolume,
    FlashVolume, KernelRunStop, KernelServices, SelfSegmentService,
};
use cellgov_boot::{BootSink, GuestProcess, GuestStream, KeyVaultSource, Stream};
use cellgov_diag::{Record, Value};
use cellgov_exec::{MfcAccess, MfcSlbEntry, MfcTranslationRegisters};
use cellgov_install::keys::{KeyVault, KeyVaultError};
use cellgov_install::self_image::{into_plaintext_elf, KeyPolicy};
use cellgov_install::store::{ArtifactKind, InstallRecord, StoreLayout, DEFAULT_VFS_ROOT};
use cellgov_lv1_archive::{self as archive, REPOSITORY_LOGGED_FIRMWARE, REPOSITORY_READ};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::{translate_mfc_address, PpuExecutionUnit};
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_CALL;
use cellgov_ps3_abi::hw::ppu_mmu::SEGMENT_LOG2;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_PR;
use cellgov_ps3_abi::hw::spu_slb::MFC_SLB_ENTRIES;
use cellgov_ps3_abi::lv2::syscall::PROCESS_GETPID;
use cellgov_testkit::scratch::scratch_labeled;
use cellgov_trace::{TraceReader, TraceRecord};

#[path = "common/boot_log_difference.rs"]
mod boot_log_difference;
use boot_log_difference::assert_same_logs;

#[path = "common/boot_log_messages.rs"]
mod boot_log_messages;

#[path = "common/installed_firmware.rs"]
mod installed_firmware;

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The PUP SHA-256 and the stored kernel of each installed firmware
/// entry that stores one, keyed by version.
fn stored_kernels(root: &Path) -> BTreeMap<String, (String, PathBuf)> {
    let layout = StoreLayout::new(root.join(DEFAULT_VFS_ROOT));
    let records = layout.installs_dir().join(ArtifactKind::Firmware.as_str());
    let entries = std::fs::read_dir(&records)
        .unwrap_or_else(|e| panic!("read firmware install records {}: {e}", records.display()));
    let mut kernels = BTreeMap::new();
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("read an entry of {}: {e}", records.display()))
            .path();
        if !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".install.toml"))
        {
            continue;
        }
        let record = InstallRecord::parse(&read(&path))
            .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
        let Some(kernel) = record.core_os.as_ref().and_then(|c| c.kernel.as_ref()) else {
            continue;
        };
        let entry_dir = layout.resolve_store_path(&record.artifact.store_path);
        kernels.insert(
            record.artifact.version.clone(),
            (record.source.sha256.to_hex(), kernel.path_in(&entry_dir)),
        );
    }
    kernels
}

/// The command that boots the kernel of the firmware `fw`, which
/// [`stored_kernels`] found. Its logs go to `log` and its table to `output`.
fn census(fw: &str, stored: &(String, PathBuf), log: &Path, output: &Path) -> Command {
    let (pup_sha256, kernel) = stored;
    let mut command = Command::new(env!("CARGO_BIN_EXE_cellgov"));
    command
        .args(["dev", "repository-census", "--log-dir"])
        .arg(log)
        .arg(kernel)
        .args(["--fw", fw, "--pup-sha256", pup_sha256])
        .arg("--output-dir")
        .arg(output)
        .env_remove("CELLGOV_PS3_VFS_ROOT")
        .current_dir(installed_firmware::workspace_root());
    command
}

/// Checks that `messages` are the warnings about calls with a gap, and then the
/// summary of them.
///
/// # Panics
///
/// Panics if a message is of another kind. Panics if the summary does not name
/// the call of each warning one time, and no other call.
fn check_gaps(messages: &[(String, String)]) {
    let [warnings @ .., (level, summary)] = messages else {
        panic!("no summary of the gaps");
    };
    let rows = summary.strip_prefix("gaps:\n").expect("a summary");
    assert_eq!(level, "INFO");
    let mut rows: Vec<String> = rows
        .lines()
        .map(|row| row.split_once("x  ").expect("a count").1.to_string())
        .collect();
    let mut calls: Vec<String> = warnings
        .iter()
        .map(|(level, text)| {
            assert_eq!(level, "WARN", "{text}");
            assert!(text.starts_with("lv1: Not modelled: "), "{text}");
            let (call, rest) = text.split_once(" returned ").expect("a result");
            let (_, place) = rest.split_once(", pc ").expect("an address");
            let (pc, _) = place.split_once(", thread ").expect("a thread");
            format!("{call}, pc {pc}")
        })
        .collect();
    rows.sort();
    calls.sort();
    assert_eq!(rows, calls);
}

#[test]
fn firmware_boots_reextract_byte_identical_repository_reads_and_show_the_kernels_text() {
    let root = installed_firmware::workspace_root();
    let committed = root.join("docs/reference/lv1").join(REPOSITORY_READ.file());
    let stored = stored_kernels(root);
    let output = scratch_labeled("repository_census_firmware");
    let guest = output.join("guest.bin");
    let log = output.join("log");

    assert_eq!(REPOSITORY_LOGGED_FIRMWARE.len(), 1);
    for fw in REPOSITORY_LOGGED_FIRMWARE {
        let stored_kernel = stored.get(*fw).unwrap_or_else(|| {
            panic!("firmware {fw}: no installed entry stores a kernel; install that firmware")
        });
        let (pup_sha256, kernel) = stored_kernel;
        let result = census(fw, stored_kernel, &log, &output)
            .arg("--guest-output")
            .arg(&guest)
            .output()
            .expect("run repository-census");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            result.status.success(),
            "repository-census firmware {fw} from {} failed:\n{stderr}",
            kernel.display(),
        );
        let text = read(&guest);
        assert!(text.contains("lv2(2): "), "{text}");
        let shown: Vec<_> = text.lines().map(|line| format!("guest: {line}")).collect();
        let (guest_lines, boot_lines): (Vec<_>, Vec<_>) =
            stderr.lines().partition(|line| line.starts_with("guest: "));
        assert_eq!(guest_lines, shown);
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(!stdout.contains("guest: "), "{stdout}");
        let mut runs = boot_log_messages::run_folders(&log);
        let run = runs.pop().expect("the run of this boot");
        let name = run.file_name().expect("a name").to_string_lossy();
        let label = name
            .split_once("Z-")
            .and_then(|(_, rest)| rest.rsplit_once("-p"));
        assert_eq!(
            label.map(|(label, _)| label),
            Some(&*format!("lv2-kernel-fw{fw}"))
        );
        // This kernel stops before its first process.
        assert_eq!(read(&run.join("kernel.tty")), text);
        assert_eq!(read(&run.join("game.tty")), "");
        let report = read(&run.join("cellgov.log"));
        let below_store = kernel
            .strip_prefix(root.join(DEFAULT_VFS_ROOT))
            .expect("the store holds the kernel")
            .display()
            .to_string();
        let [.., command, logged_title, logged_fw] = boot_log_messages::head(&report);
        assert!(
            command.starts_with("cellgov dev repository-census --log-dir .. "),
            "{command}"
        );
        // The start of the path depends on where the checkout is, because the log
        // writes a path below the home folder relative to that folder.
        assert!(
            logged_title.starts_with("none, the LV2 kernel ")
                && logged_title.ends_with(&below_store),
            "{logged_title}"
        );
        assert_eq!(logged_fw, *fw);
        // The log writes the scratch folder, two levels above the run folder, as
        // `..` twice.
        let up = Path::new("..").join("..").display().to_string();
        let printed = stdout.replace(&output.display().to_string(), &up);
        let mut logged = boot_log_messages::messages(&report);
        let mut timeline = boot_log_messages::messages(&read(&run.join("timeline.log")));
        let kernel_lines = text.trim_end_matches('\n').split('\n');
        let kernel_lines: Vec<_> = kernel_lines
            .map(|line| match line {
                "" => "kernel:".to_string(),
                line => format!("kernel: {line}"),
            })
            .collect();
        assert_eq!(
            boot_log_messages::take_guest_lines(&mut timeline),
            kernel_lines
        );
        assert_eq!(timeline, logged);
        let end = boot_log_messages::take_end(&mut logged);
        assert!(end.starts_with("exit 0, boot stopped, "), "{end}");

        // The report on stdout comes after the messages of the boot.
        let gaps_at = logged
            .iter()
            .position(|(_, text)| text.starts_with("gaps:"));
        let mut boot = logged;
        let logged = boot.split_off(gaps_at.expect("the end of the boot") + 1);
        // This kernel stops before its first process.
        let is_stage = |(_, text): &mut (String, String)| text.starts_with("stage: ");
        let stages: Vec<_> = boot.extract_if(.., is_stage).collect();
        let [(level, stage)] = &stages[..] else {
            panic!("{stages:?}");
        };
        assert_eq!(level, "INFO");
        assert!(stage.starts_with("stage: kernel at 0x"), "{stage}");
        check_gaps(&boot);
        let lines: Vec<_> = boot.iter().flat_map(|(_, text)| text.lines()).collect();
        assert_eq!(boot_lines, lines);
        // `messages` leaves out a `boot:` that the log can have added.
        let bare = |line: &str| line.strip_prefix("boot: ").unwrap_or(line).to_string();
        let printed: Vec<String> = printed.lines().map(bare).collect();
        // Only the log has the history of the stop.
        let stops = logged.iter().filter(|(level, _)| level == "FATAL");
        assert_eq!(stops.count(), 1, "{logged:?}");
        let logged = logged.iter().flat_map(|(level, text)| {
            let (own, history) = text.split_once("\nrecent calls:").unwrap_or((text, ""));
            assert_eq!(history.is_empty(), level != "FATAL", "{text}");
            own.lines()
        });
        // The report has details too, which the log leaves out.
        let mut printed = printed.iter();
        for line in logged.map(bare) {
            assert!(printed.any(|p| *p == line), "{line}: {stdout}");
        }

        // No record of a run that ends at its step cap is a failure.
        let capped = census(fw, stored_kernel, &log, &output)
            .args(["--max-steps", "1000", "--log-level", "debug"])
            .output()
            .expect("run repository-census");
        let stderr = String::from_utf8_lossy(&capped.stderr);
        assert_eq!(capped.status.code(), Some(1), "{stderr}");
        let run = { boot_log_messages::run_folders(&log).pop() }.expect("the capped run");
        let report = read(&run.join("cellgov.log"));
        let mut records = boot_log_messages::messages(&report);
        assert_eq!(boot_log_messages::take_end(&mut records), "exit 1, error");
        let (level, error) = records.pop().expect("the error");
        assert_eq!(level, "INFO", "{report}");
        assert!(
            error.starts_with("repository-census: no rows, 1000 steps, ")
                && error.ends_with(" reads: --max-steps 1000 reached"),
            "{error}"
        );
        let has = |wanted: &str| records.iter().any(|(level, _)| level == wanted);
        assert!(!has("FATAL") && has("DEBUG"), "{report}");
        // At this level the log has each line of the report.
        let bare = |line: &str| line.strip_prefix("boot: ").unwrap_or(line).to_string();
        let all: Vec<String> = records
            .iter()
            .flat_map(|(_, text)| text.lines().map(bare))
            .collect();
        let scratch = output.display().to_string();
        let stdout = String::from_utf8_lossy(&capped.stdout).replace(&scratch, &up);
        for line in stdout.lines() {
            assert!(all.contains(&bare(line)), "{line}:\n{report}");
        }

        // The volume refuses a name that starts with a full stop. The refusal
        // comes after the check of the kernel, and it adds no log.
        let tree = output.join(format!("dev_flash-{fw}"));
        std::fs::create_dir(&tree).expect("create the tree");
        std::fs::write(tree.join(".name"), "").expect("write the file");
        let manifest = format!(
            "format_version = 2\n[firmware]\nimage_version = \"0x0\"\nversion = \"{fw}\"\n\
             pup_sha256 = \"{pup_sha256}\"\n"
        );
        std::fs::write(tree.join("firmware.toml"), manifest).expect("write the manifest");
        let runs = || boot_log_messages::run_folders(&log).len();
        let before = runs();
        let refused = census(fw, stored_kernel, &log, &output)
            .arg("--dev-flash")
            .arg(&tree)
            .output()
            .expect("run repository-census");
        let stderr = String::from_utf8_lossy(&refused.stderr);
        let refusal = "repository-census: /dev_flash volume: the volume cannot hold the name of ";
        assert!(
            !refused.status.success() && stderr.contains(refusal),
            "{stderr}"
        );
        assert_eq!(runs(), before, "the refused census left a log");
    }

    let extracted = read(&output.join(REPOSITORY_READ.file()));
    cellgov_archive::parse(&REPOSITORY_READ, &extracted).expect("the re-extracted table parses");
    if std::env::var_os("CELLGOV_REGENERATE").is_some_and(|v| v == "1") {
        std::fs::write(&committed, &extracted)
            .unwrap_or_else(|e| panic!("write {}: {e}", committed.display()));
        return;
    }
    assert_eq!(
        extracted,
        read(&committed),
        "{} changed during firmware re-extraction; regenerate with:\n  {}",
        REPOSITORY_READ.file(),
        archive::REPOSITORY_REGENERATE
    );
}

#[test]
fn two_boots_of_the_kernel_write_identical_logs_after_the_head() {
    // The kernel prints its first three lines before this step.
    const STEPS: &str = "17000";
    let fw = installed_firmware::TEST_FIRMWARE_VERSION;
    let stored = stored_kernels(installed_firmware::workspace_root());
    let stored_kernel = stored.get(fw).expect("the stored kernel");
    let output = scratch_labeled("repository_census_replay");
    let levels = ["info", "trace"];
    std::thread::scope(|scope| {
        for level in levels {
            let mut command = census(fw, stored_kernel, &output.join(level), &output);
            command.args(["--max-steps", STEPS, "--log-level", level]);
            // Two boots at one time would write the same `latest.txt`.
            scope.spawn(move || {
                for _ in 0..2 {
                    let boot = command.output().expect("run repository-census");
                    let stderr = String::from_utf8_lossy(&boot.stderr);
                    assert_eq!(boot.status.code(), Some(1), "{level}: {stderr}");
                    assert!(stderr.contains("--max-steps 17000 reached"), "{stderr}");
                }
            });
        }
    });
    for level in levels {
        let runs = boot_log_messages::run_folders(&output.join(level));
        let [first, second] = &runs[..] else {
            panic!("{level}: {runs:?}");
        };
        assert_eq!(read(&first.join("kernel.tty")).lines().count(), 3);
        let timeline = read(&first.join("timeline.log"));
        assert_eq!(timeline.contains(" DEBUG lv1: "), level == "trace");
        assert_same_logs(&format!("the kernel at {level}"), first, second);
    }
}

struct OperatorVault(KeyVault);

impl KeyVaultSource for OperatorVault {
    fn vault_for(&self, _bytes: &[u8]) -> Result<&KeyVault, &KeyVaultError> {
        Ok(&self.0)
    }
}

/// The step cap of the two boots that one test compares. The first process
/// starts below it. A traced boot to the first refusal takes minutes.
const MAX_STEPS: usize = 150_000;

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// The word at the address `at` of the first segment of the kernel `elf`.
fn kernel_word(elf: &[u8], at: u64) -> u32 {
    let field = |at: usize| u64::from_be_bytes(*elf[at..].first_chunk().expect("a doubleword"));
    // The first program header follows the ELF header.
    let (offset, vaddr) = (field(0x48), field(0x50));
    let at = usize::try_from(at - vaddr + offset).expect("an offset in the file");
    u32::from_be_bytes(*elf[at..].first_chunk().expect("a word"))
}

/// The kernel of the installed 4.93 entry, and the services that give it
/// `/dev_flash` and its program segments.
fn kernel_and_services() -> (Vec<u8>, KernelServices) {
    let store = installed_firmware::workspace_root().join(DEFAULT_VFS_ROOT);
    // The error stays unprinted, so that a test log shows nothing of the
    // operator's vault.
    let vault = KeyVault::load_for_vfs(&store).unwrap_or_else(|_| panic!("the key vault"));
    let tree = installed_firmware::dev_flash();
    let kernel = tree.with_file_name("core_os").join("lv2_kernel.self");
    let raw = std::fs::read(&kernel).unwrap_or_else(|e| panic!("{}: {e}", kernel.display()));
    let elf = into_plaintext_elf(raw, &vault, KeyPolicy::AppOnly)
        .unwrap_or_else(|e| panic!("decrypt {}: {e}", kernel.display()));
    let segments = SelfSegmentService::new(&OperatorVault(vault))
        .unwrap_or_else(|e| panic!("the segment service: {e}"));
    let volume = FlashVolume::of_tree(&tree).unwrap_or_else(|e| panic!("the volume: {e}"));
    let services = KernelServices {
        dev_flash: Some(Arc::new(volume)),
        segments: Some(Arc::new(segments)),
        ..KernelServices::default()
    };
    (elf, services)
}

/// The doubleword at the kernel address `ea`, as supervisor code with the
/// registers `sup` reads it from `memory`.
fn kernel_doubleword(memory: &GuestMemory, sup: &SupervisorState, ea: u64) -> u64 {
    let held = sup
        .slb
        .iter()
        .find(|entry| entry.valid() && entry.esid_v >> SEGMENT_LOG2 == ea >> SEGMENT_LOG2)
        .unwrap_or_else(|| panic!("no SLB entry for {ea:#x}"));
    let mut slb = [MfcSlbEntry::default(); MFC_SLB_ENTRIES];
    slb[0] = MfcSlbEntry {
        esid: held.esid_v,
        vsid: held.vsid_flags,
    };
    let registers = MfcTranslationRegisters {
        slb,
        sdr: sup.partition.sdr1().expect("a page table"),
        page_sizes: sup.partition.lb(),
        problem_state: false,
    };
    let page = translate_mfc_address(&registers, memory, ea, MfcAccess::Get)
        .unwrap_or_else(|e| panic!("translate {ea:#x}: {e}"));
    let range = ByteRange::new(GuestAddr::new(page.ra + (ea - page.ea)), 8).expect("a range");
    let bytes = memory.read(range).expect("the kernel's data");
    u64::from_be_bytes(*bytes.first_chunk().expect("a doubleword"))
}

/// The thread that the kernel runs on the hardware thread with the registers
/// `sup`, from the kernel's own data. The entry of every system call reads it
/// there [OFW-4.93 lv2_kernel a:0x8000000000275A94-0x8000000000275A9C].
fn kernels_thread(memory: &GuestMemory, sup: &SupervisorState) -> u64 {
    let at = kernel_doubleword(memory, sup, sup.sprg[0] + 104);
    kernel_doubleword(memory, sup, at)
}

/// The process of [`kernels_thread`], as the address of the kernel's data for
/// it [OFW-4.93 lv2_kernel a:0x8000000000007E4C-0x8000000000007E80].
fn kernels_process(memory: &GuestMemory, sup: &SupervisorState) -> u64 {
    kernel_doubleword(memory, sup, kernels_thread(memory, sup) + 128)
}

/// The names of the records about hypercalls, about what CellGov lacks and about
/// the stages of a boot.
const OTHER_RECORDS: [&str; 4] = ["call", "call_with_gap", "gaps", "stage"];

/// The records of a boot that the test did not read yet, without
/// [`OTHER_RECORDS`], and the process of each text of a program.
#[derive(Default)]
struct Records(RefCell<Vec<Record>>, RefCell<Vec<GuestProcess>>);

impl BootSink for Records {
    fn record(&self, _: Stream, record: &Record) {
        if !OTHER_RECORDS.contains(&record.event.name) {
            self.0.borrow_mut().push(record.clone());
        }
    }
    fn guest_text(&self, stream: GuestStream, _: &[u8]) {
        if let GuestStream::Tty { process, .. } = stream {
            self.1.borrow_mut().push(process);
        }
    }
}

fn number(record: &Record, name: &str) -> u64 {
    match record.event.field(name) {
        Some(Value::Unsigned(value)) => *value,
        // `name (number)` or the number alone. An error code has 32 bits.
        Some(Value::Text(text)) => {
            let number = text.rsplit_once(" (").map_or(&**text, |(_, number)| number);
            let number = number.trim_end_matches(')');
            let parsed = match number.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16),
                None => number.parse(),
            };
            parsed.unwrap_or_else(|e| panic!("{text:?}: {e}"))
        }
        other => panic!("{name} is {other:?} in {record:?}"),
    }
}

#[test]
fn each_return_and_each_text_goes_to_the_thread_and_the_process_that_the_kernel_names() {
    let (elf, mut services) = kernel_and_services();
    let tree = installed_firmware::dev_flash().with_file_name("dev_flash3");
    let flash3 = FlashVolume::of_dev_flash3_tree(&tree);
    services.dev_flash3 = Some(Arc::new(flash3.unwrap_or_else(|e| panic!("{e}"))));
    services.dev_flash2 = Some(Arc::new(FlashVolume::empty_dev_flash2()));
    let disk = scratch_labeled("system_call_returns");
    let disk = DiskVolume::of_tree(&disk).unwrap_or_else(|e| panic!("the disk: {e}"));
    services.dev_hdd0 = Some(Arc::new(disk));
    services.dev_hdd1 = Some(Arc::new(CacheVolume::empty()));

    let records = Records::default();
    // The kernel's thread and the hardware thread of each call with no return
    // yet, by the step of the call.
    let mut open: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    let (mut returned, mut moved) = (0, 0);
    // What the kernel returned from `sys_process_getpid`, by its process.
    let mut pids = BTreeMap::new();
    // The kernel's process of each text, and the process that the text names.
    let mut writers = BTreeSet::new();
    run_kernel_watched(
        &elf,
        installed_firmware::TEST_FIRMWARE_VERSION,
        10_000_000,
        &services,
        &records,
        &mut |rt, unit| {
            let ppu = rt.registry().get(unit).expect("the unit").as_any();
            let state = ppu.downcast_ref::<PpuExecutionUnit>().expect("a PPU");
            let state = state.state();
            let sup = state.supervisor().expect("supervisor registers");
            for record in records.0.take() {
                assert_eq!(record.event.name, "system_call_return", "{record:?}");
                let call = open.remove(&number(&record, "from"));
                let (thread, on) = call.unwrap_or_else(|| panic!("no call of {record:?}"));
                assert_eq!(kernels_thread(rt.memory(), sup), thread, "{record:?}");
                let value = number(&record, "value") as u32;
                assert_eq!(value, state.gpr[3] as u32, "{record:?}");
                if number(&record, "call") == PROCESS_GETPID {
                    let process = kernels_process(rt.memory(), sup);
                    pids.insert(process, GuestProcess::Id(value));
                }
                returned += 1;
                moved += u32::from(on != unit.raw());
            }
            for named in records.1.take() {
                writers.insert((kernels_process(rt.memory(), sup), named));
            }
            if state.pc == VECTOR_SYSTEM_CALL && sup.srr1 & MSR_PR != 0 {
                let thread = kernels_thread(rt.memory(), sup);
                open.insert(rt.steps_taken() as u64, (thread, unit.raw()));
            }
        },
    )
    .unwrap_or_else(|e| panic!("start the kernel: {e}"));
    assert!(
        returned > 0 && moved > 0,
        "{returned} returns, {moved} moved"
    );
    assert!(!writers.is_empty(), "no text");
    for (process, named) in &writers {
        assert_eq!(pids.get(process), Some(named), "process at {process:#x}");
    }
    // The stop of the run gives one record for each call that is still open.
    let left: Vec<u64> = records.0.take().iter().map(|r| number(r, "step")).collect();
    assert!(!open.is_empty(), "no call is open at the stop");
    assert_eq!(left, open.into_keys().collect::<Vec<_>>());
}

#[test]
fn two_boots_of_the_kernel_give_equal_records_and_state_and_enter_the_first_process_by_rfid() {
    let (elf, services) = kernel_and_services();
    let fw = installed_firmware::TEST_FIRMWARE_VERSION;
    let boot = || {
        run_kernel_traced(&elf, fw, MAX_STEPS, &services)
            .unwrap_or_else(|e| panic!("start the kernel: {e}"))
    };
    let first = boot();
    let second = boot();
    // The runs are too large to print.
    assert!(first == second, "two boots differ");
    let untraced = run_kernel_with_services(&elf, fw, MAX_STEPS, &services)
        .unwrap_or_else(|e| panic!("start the kernel: {e}"));
    assert!(first.run == untraced, "the records change the boot");
    assert_eq!(first.run.stop, KernelRunStop::StepCap);

    let process = first.run.progress.first_process.expect("a first process");
    let from = process.from.expect("the address of the instruction");
    assert_eq!(kernel_word(&elf, from), RFID, "0x{from:x}");
    assert!(process.step < first.run.steps, "{process:?}");

    let (mut calls, mut answers, mut interrupts) = (0, 0, 0);
    for record in TraceReader::new(&first.records) {
        match record.expect("a record") {
            TraceRecord::HypercallEntered { .. } => calls += 1,
            TraceRecord::HypercallReturned { .. } => answers += 1,
            TraceRecord::InterruptDelivered { thread, .. } => {
                assert!(thread.is_some(), "an interrupt of no hardware thread");
                interrupts += 1;
            }
            _ => {}
        }
    }
    // Only a refused call has no answer, and it ends a boot.
    assert!(calls > 0);
    assert_eq!(answers, calls);
    assert!(interrupts > 0);
}
