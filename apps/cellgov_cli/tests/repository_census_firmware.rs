//! Reproduces the committed repository read log by booting each logged
//! firmware's stored kernel from the operator-owned installed firmware, and
//! holds two boots of the 4.93 kernel against each other.
//!
//! With `CELLGOV_REGENERATE=1` set, the first test writes the re-extracted
//! table over the committed one and compares nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cellgov_boot::kernel::{
    run_kernel_traced, run_kernel_with_services, FlashVolume, KernelRunStop, KernelServices,
    SelfSegmentService,
};
use cellgov_boot::KeyVaultSource;
use cellgov_install::keys::{KeyVault, KeyVaultError};
use cellgov_install::self_image::{into_plaintext_elf, KeyPolicy};
use cellgov_install::store::{ArtifactKind, InstallRecord, StoreLayout, DEFAULT_VFS_ROOT};
use cellgov_lv1_archive::{self as archive, REPOSITORY_LOGGED_FIRMWARE, REPOSITORY_READ};
use cellgov_testkit::scratch::scratch_labeled;
use cellgov_trace::{TraceReader, TraceRecord};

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
        let (pup_sha256, kernel) = stored.get(*fw).unwrap_or_else(|| {
            panic!("firmware {fw}: no installed entry stores a kernel; install that firmware")
        });
        let result = Command::new(env!("CARGO_BIN_EXE_cellgov"))
            .args(["dev", "repository-census", "--log-dir"])
            .arg(&log)
            .arg(kernel)
            .args(["--fw", fw, "--pup-sha256", pup_sha256])
            .arg("--output-dir")
            .arg(output.as_ref())
            .arg("--guest-output")
            .arg(&guest)
            .env_remove("CELLGOV_PS3_VFS_ROOT")
            .current_dir(root)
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
        assert_eq!(stderr.lines().collect::<Vec<_>>(), shown);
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
        assert_eq!(read(&run.join("TTY.log")), text);
        let report = read(&run.join("debug.log"));
        // The log hides the store and the temporary directory.
        let below_store = kernel
            .strip_prefix(root.join(DEFAULT_VFS_ROOT))
            .expect("the store holds the kernel")
            .display()
            .to_string();
        let title = format!(
            "none, the LV2 kernel <vfs>/{}",
            below_store.replace('\\', "/")
        );
        let [.., command, logged_title, logged_fw] = boot_log_messages::head(&report);
        assert!(
            command.starts_with("cellgov dev repository-census --log-dir <tmp>/"),
            "{command}"
        );
        assert_eq!((logged_title, logged_fw), (title.as_str(), *fw));
        let scratch_name = output.file_name().expect("a name").to_string_lossy();
        let printed = stdout.replace(
            &output.display().to_string(),
            &format!("<tmp>/{scratch_name}"),
        );
        let mut logged = boot_log_messages::messages(&report);
        let parts = boot_log_messages::take_guest_prints(&mut logged, text.as_bytes());
        // No message comes while the kernel runs, so one record has all its text.
        assert_eq!(parts, [text.as_bytes()]);
        let end = boot_log_messages::take_end(&mut logged);
        assert!(end.starts_with("exit 0, boot stopped, "), "{end}");
        // `messages` leaves out a `boot:` that the log can have added.
        let bare = |line: &str| line.strip_prefix("boot: ").unwrap_or(line).to_string();
        let printed: Vec<String> = printed.lines().map(bare).collect();
        let logged = logged.iter().flat_map(|(_, text)| text.lines());
        assert_eq!(logged.map(bare).collect::<Vec<_>>(), printed);
        let brief = boot_log_messages::messages(&read(&run.join("CellGov.log")));
        let problems = brief.iter().filter(|(level, _)| level == "ERROR");
        assert_eq!(problems.count(), 1, "{brief:?}");
        assert!(brief.len() <= 10, "{brief:?}");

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
        let refused = Command::new(env!("CARGO_BIN_EXE_cellgov"))
            .args(["dev", "repository-census", "--log-dir"])
            .arg(&log)
            .arg(kernel)
            .args(["--fw", fw, "--pup-sha256", pup_sha256])
            .arg("--output-dir")
            .arg(output.as_ref())
            .arg("--dev-flash")
            .arg(&tree)
            .current_dir(root)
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

#[test]
fn two_boots_of_the_kernel_give_equal_records_and_state_and_enter_the_first_process_by_rfid() {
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
    let mut services = KernelServices {
        dev_flash: Some(Arc::new(volume)),
        ..KernelServices::default()
    };
    services.segments = Some(Arc::new(segments));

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
