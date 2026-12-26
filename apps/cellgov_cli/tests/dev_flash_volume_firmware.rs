//! Reads the `/dev_flash` volume of the installed 4.93 tree back. The tests
//! also give that volume, the empty `/dev_flash2` volume and a `/dev_flash3`
//! volume of made-up files to the kernel of the same entry.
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
use cellgov_testkit::fat::FatReader;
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
    let reader = FatReader::mount(REGION_SECTORS, |start, bytes| {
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

/// The kernel `elf` with `number` as the number of the flash device in the
/// kernel's own mount. The kernel loads the number 1 with `li r9, 1`
/// [OFW-4.93 lv2_kernel a:0x800000000026C944].
fn with_flash_number(elf: &[u8], number: u8) -> Vec<u8> {
    const LOAD_NUMBER: u64 = 0x8000_0000_0026_C944;
    // The first program header follows the ELF header, and its segment holds
    // the code.
    let field = |at: usize| u64::from_be_bytes(elf[at..at + 8].try_into().expect("8 bytes"));
    let (offset, vaddr) = (field(0x48), field(0x50));
    let at = usize::try_from(LOAD_NUMBER - vaddr + offset).expect("an offset in the file");
    assert_eq!(elf[at..at + 4], [0x39, 0x20, 0, 1], "li r9, 1");
    let mut elf = elf.to_vec();
    elf[at + 3] = number;
    elf
}

#[test]
fn the_kernel_mounts_each_volume_and_finds_a_program_through_12_bit_links() {
    let tree = installed_firmware::dev_flash();
    let store = installed_firmware::workspace_root().join(DEFAULT_VFS_ROOT);
    let vault = KeyVault::load_for_vfs(&store).unwrap_or_else(|e| panic!("the keys: {e}"));
    let kernel = tree.with_file_name("core_os").join("lv2_kernel.self");
    let raw = std::fs::read(&kernel).unwrap_or_else(|e| panic!("{}: {e}", kernel.display()));
    let elf = into_plaintext_elf(raw, &vault, KeyPolicy::AppOnly)
        .unwrap_or_else(|e| panic!("decrypt {}: {e}", kernel.display()));
    // A made-up tree with the program that the kernel opens after its mount.
    // The entry of the program is in the third cluster of its directory, so
    // the kernel's lookup must follow the 12-bit links of that directory.
    let flash3 = scratch_labeled("dev_flash3_volume");
    let directory = flash3.join("sys/internal");
    std::fs::create_dir_all(&directory).expect("make the tree");
    for number in 10..50 {
        std::fs::write(directory.join(format!("A{number}")), []).expect("write a file");
    }
    std::fs::write(directory.join("sys_init_osd.self"), [0x5A; 1024]).expect("write a file");
    // The kernel mounts only `/dev_flash` by itself, as the number 1 of its
    // flash device. The shell mounts `/dev_flash2` and `/dev_flash3` as the
    // numbers 2 and 3 of the same device. Thus the other runs change the
    // number in the kernel's own mount.
    // Each run starts with two reads of the boot sector and one read of the
    // smaller of the first FAT and 32 KiB
    // [OFW-4.93 lv2_kernel a:0x800000000016999C-0x80000000001699D0].
    // With `/dev_flash3`, the root directory, `sys`, the 3 clusters of
    // `internal` and the first sector of the program follow.
    // Facts: `lv2.fat.mount.flash2_device`, `lv2.fat.mount.flash3_device`.
    let volumes = [
        (
            "/dev_flash",
            1,
            FlashVolume::of_tree(&tree).unwrap_or_else(|e| panic!("the volume: {e}")),
            &[(0, 1), (0, 1), (1, 64)][..],
        ),
        (
            "/dev_flash2",
            2,
            FlashVolume::empty_dev_flash2(),
            &[(0, 1), (0, 1), (1, 64)],
        ),
        (
            "/dev_flash3",
            3,
            FlashVolume::of_dev_flash3_tree(&flash3).unwrap_or_else(|e| panic!("the volume: {e}")),
            &[(0, 1), (0, 1), (1, 3), (7, 32), (39, 1), (40, 3), (43, 1)],
        ),
    ];
    for (name, number, volume, first_reads) in volumes {
        let source = Arc::new(RecordedVolume {
            volume,
            reads: Mutex::default(),
        });
        let elf = with_flash_number(&elf, number);
        let firmware = installed_firmware::TEST_FIRMWARE_VERSION;
        // The other regions have no source, so a read of one stops the run.
        let mut services = KernelServices::default();
        match number {
            1 => services.dev_flash = Some(source.clone()),
            2 => services.dev_flash2 = Some(source.clone()),
            _ => services.dev_flash3 = Some(source.clone()),
        }
        let run = run_kernel_with_services(&elf, firmware, 100_000, &services)
            .unwrap_or_else(|e| panic!("start the kernel: {e}"));
        let reads = source.reads.lock().expect("the lock of the reads");
        assert_eq!(
            reads.get(..first_reads.len()),
            Some(first_reads),
            "{name}: {reads:?}"
        );
        // The kernel prints the result after the mount returns.
        let console = String::from_utf8_lossy(&run.console);
        let results: Vec<_> = console
            .lines()
            .filter_map(|line| line.split_once("mounting the flash file system : "))
            .map(|(_, result)| result)
            .collect();
        assert_eq!(results, ["OK"], "{name}: {console}");
    }
}

#[test]
fn the_kernel_gets_its_flash_sectors_only_with_the_options() {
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
            command.arg("--empty-dev-flash2");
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
    let sources = format!(
        "repository-census: region 2 of storage device 4 has the sector source {}; \
         region 3 of storage device 4 has the sector source {}",
        Sha256(volume.identity()).to_hex(),
        Sha256(FlashVolume::empty_dev_flash2().identity()).to_hex()
    );
    assert_eq!(with.lines().next(), Some(sources.as_str()));
    let declared = "repository-census: the volume of region 3 is empty, and CellGov declares it: \
                    no source gives the console's";
    assert!(with.lines().any(|line| line == declared), "{with}");
    assert!(!without.contains(declared), "{without}");
    assert!(with.contains("stopped at"), "{with}");
    assert!(!with.contains(missing), "{with}");
}
