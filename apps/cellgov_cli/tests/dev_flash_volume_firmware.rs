//! Reads the `/dev_flash` volume of the installed 4.93 tree back, and gives it
//! to the kernel of the same entry.
//!
//! Requires:
//! - the `installed-firmware-tests` feature;
//! - an installed 4.93 entry with its kernel.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use cellgov_boot::kernel::{run_kernel_with_services, FlashVolume, KernelServices};
use cellgov_install::firmware_verify::load_manifest;
use cellgov_install::keys::KeyVault;
use cellgov_install::manifest::Sha256;
use cellgov_install::self_image::{into_plaintext_elf, KeyPolicy};
use cellgov_install::store::DEFAULT_VFS_ROOT;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_testkit::fat16::Fat16Reader;
use cellgov_testkit::scratch::scratch_labeled;

#[path = "common/installed_firmware.rs"]
mod installed_firmware;

/// The number of sectors in region 2 of the flash device.
const REGION_SECTORS: u64 = 0x6_3E00;

/// Adds each file below `directory` with its bytes, and each directory with
/// `None`, to `found`, by its path from the root of the tree.
fn collect(directory: &Path, parent: &str, found: &mut BTreeMap<String, Option<Vec<u8>>>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|e| panic!("list {}: {e}", directory.display()));
    for entry in entries {
        let host = entry.expect("a directory entry").path();
        let name = host.file_name().and_then(|name| name.to_str());
        let path = format!("{parent}{}", name.expect("a Unicode name"));
        if host.is_dir() {
            collect(&host, &format!("{path}/"), found);
            found.insert(path, None);
        } else {
            let bytes = std::fs::read(&host).unwrap_or_else(|e| panic!("read {path}: {e}"));
            found.insert(path, Some(bytes));
        }
    }
}

#[test]
fn an_independent_reader_finds_each_file_of_the_installed_tree() {
    let root = installed_firmware::dev_flash();
    let mut expected = BTreeMap::new();
    collect(&root, "", &mut expected);
    // CellGov's own manifest is no file of the console.
    assert!(expected.remove("firmware.toml").is_some());
    let files = expected.values().filter(|bytes| bytes.is_some()).count();
    assert!(files > 900, "{files} files");

    let volume = FlashVolume::of_tree(&root).unwrap_or_else(|e| panic!("the volume: {e}"));
    let reader = Fat16Reader::mount(REGION_SECTORS, |start, bytes| {
        volume
            .read(start, bytes)
            .unwrap_or_else(|e| panic!("sector {start}: {e}"));
    });
    let mut found = BTreeMap::new();
    for entry in reader.entries() {
        let previous = found.insert(entry.path, entry.content);
        assert!(previous.is_none(), "the volume holds one path two times");
    }
    let missing: Vec<_> = expected
        .keys()
        .filter(|p| !found.contains_key(*p))
        .collect();
    let extra: Vec<_> = found
        .keys()
        .filter(|p| !expected.contains_key(*p))
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:?}, extra {extra:?}"
    );
    for (path, bytes) in &expected {
        assert!(found[path] == *bytes, "the content of {path}");
    }
}

/// A [`FlashVolume`] that keeps the first sector and the sector count of
/// each read, in order.
#[derive(Debug)]
struct RecordedVolume {
    volume: FlashVolume,
    /// A [`SectorSource`] is `Sync` and `read` takes `&self`, so a lock guards the list.
    reads: Mutex<Vec<(u64, usize)>>,
}

impl SectorSource for RecordedVolume {
    fn identity(&self) -> [u8; 32] {
        self.volume.identity()
    }

    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        let mut reads = self.reads.lock().expect("the lock of the reads");
        reads.push((start, sectors.len() / 512));
        self.volume.read(start, sectors)
    }
}

#[test]
fn the_mount_of_dev_flash_reads_the_boot_sector_two_times_and_then_32_kib_of_the_first_fat() {
    let tree = installed_firmware::dev_flash();
    let store = installed_firmware::workspace_root().join(DEFAULT_VFS_ROOT);
    let vault = KeyVault::load_for_vfs(&store).unwrap_or_else(|e| panic!("the keys: {e}"));
    let kernel = tree.with_file_name("core_os").join("lv2_kernel.self");
    let raw = std::fs::read(&kernel).unwrap_or_else(|e| panic!("{}: {e}", kernel.display()));
    let elf = into_plaintext_elf(raw, &vault, KeyPolicy::AppOnly)
        .unwrap_or_else(|e| panic!("decrypt {}: {e}", kernel.display()));
    let source = Arc::new(RecordedVolume {
        volume: FlashVolume::of_tree(&tree).unwrap_or_else(|e| panic!("the volume: {e}")),
        reads: Mutex::default(),
    });
    let firmware = installed_firmware::TEST_FIRMWARE_VERSION;
    let services = KernelServices {
        dev_flash: Some(source.clone()),
        ..KernelServices::default()
    };
    let run = run_kernel_with_services(&elf, firmware, 100_000, &services)
        .unwrap_or_else(|e| panic!("start the kernel: {e}"));
    let reads = source.reads.lock().expect("the lock of the reads");
    // [OFW-4.93 lv2_kernel a:0x800000000016999C-0x80000000001699D0] The mount
    // reads the smaller of the FAT and 32 KiB. The FAT of the volume is larger.
    assert_eq!(reads.get(..3), Some(&[(0, 1), (0, 1), (1, 64)][..]));
    // The kernel prints the result after the mount returns.
    let console = String::from_utf8_lossy(&run.console);
    let results: Vec<_> = console
        .lines()
        .filter_map(|line| line.split_once("mounting the flash file system : "))
        .map(|(_, result)| result)
        .collect();
    assert_eq!(results, ["OK"], "{console}");
}

#[test]
fn the_kernel_gets_its_dev_flash_sectors_only_with_the_tree() {
    let tree = installed_firmware::dev_flash();
    let kernel = tree.with_file_name("core_os").join("lv2_kernel.self");
    let pup = load_manifest(&tree).expect("the manifest").firmware;
    let output = scratch_labeled("dev_flash_census");
    let census = |with_tree: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cellgov"));
        command
            .args(["dev", "repository-census", "--no-log"])
            .arg(&kernel)
            .args(["--fw", &pup.version])
            .args(["--pup-sha256", &pup.pup_sha256.to_hex()])
            .arg("--output-dir")
            .arg(output.as_ref())
            .current_dir(installed_firmware::workspace_root());
        if with_tree {
            command.arg("--dev-flash").arg(&tree);
        }
        let result = command.output().expect("run repository-census");
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert!(result.status.success(), "{}", text(&result.stderr));
        text(&result.stdout) + &text(&result.stderr)
    };
    let missing = "no source gives the sectors of region 2 of storage device 4";
    let without = census(false);
    assert!(without.contains(missing), "{without}");
    let first = without.lines().next();
    assert_eq!(
        first,
        Some("repository-census: no storage region has a sector source")
    );
    let with = census(true);
    let volume = FlashVolume::of_tree(&tree).unwrap_or_else(|e| panic!("the volume: {e}"));
    let source = format!(
        "repository-census: region 2 of storage device 4 has the sector source {}",
        Sha256(volume.identity()).to_hex()
    );
    assert_eq!(with.lines().next(), Some(source.as_str()));
    assert!(with.contains("stopped at"), "{with}");
    assert!(!with.contains(missing), "{with}");
}
