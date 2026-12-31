//! Gives a `/dev_hdd0` volume to the UFS driver of the installed 4.93
//! kernel, and a `/dev_hdd1` volume to its FAT driver.
//!
//! Requires:
//! - the `installed-firmware-tests` feature;
//! - an installed 4.93 entry with its kernel.

use std::sync::Arc;

use cellgov_boot::kernel::{run_kernel_with_services, CacheVolume, DiskVolume, KernelServices};
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_testkit::scratch::scratch_labeled;

#[path = "common/installed_firmware.rs"]
mod installed_firmware;
#[path = "common/kernel_mount.rs"]
mod kernel_mount;

use kernel_mount::{kernel_elf, mount_results, patch, RecordedVolume};

/// Gives the kernel's own mount of `/dev_flash` the device and the file system
/// type of the shell's mount of `/dev_hdd0`. The mount point does not change.
///
/// The kernel then mounts the device `CELL_FS_IOS:PATA1_HDD_DRIVE` with the
/// number 0 and the type `CELL_FS_UFS`
/// [OFW-4.93 lv2_kernel a:0x800000000026C92C-0x800000000026C988]. It calls
/// the function that the shell's system call also calls
/// [OFW-4.93 lv2_kernel a:0x80000000002A0020].
fn mount_the_disk(elf: &mut [u8]) {
    let slots = [
        (
            0x8000_0000_0035_13C0,
            0x8000_0000_002D_8AA8_u64,
            0x8000_0000_002F_8698_u64,
        ),
        (
            0x8000_0000_0035_13D8,
            0x8000_0000_002E_1A80,
            0x8000_0000_002E_1A40,
        ),
    ];
    for (slot, old, new) in slots {
        patch(elf, slot, old.to_be_bytes(), new.to_be_bytes());
    }
    let (old, new) = (0x3920_0001_u32, 0x3920_0000_u32);
    patch(
        elf,
        0x8000_0000_0026_C944,
        old.to_be_bytes(),
        new.to_be_bytes(),
    );
}

#[test]
fn the_kernels_ufs_driver_mounts_the_volume_and_finds_a_program() {
    let mut elf = kernel_elf(&installed_firmware::dev_flash());
    mount_the_disk(&mut elf);
    let root = scratch_labeled("dev_hdd0_volume");
    let directory = root.join("sys/internal");
    std::fs::create_dir_all(&directory).expect("make the tree");
    for number in 10..90 {
        std::fs::write(directory.join(format!("A{number}")), []).expect("write a file");
    }
    std::fs::write(directory.join("sys_init_osd.self"), [0x5A; 1024]).expect("write a file");
    let volume = DiskVolume::of_tree(&root).unwrap_or_else(|e| panic!("the volume: {e}"));
    let source = Arc::new(RecordedVolume::new(volume));
    let services = KernelServices {
        dev_hdd0: Some(source.clone()),
        ..KernelServices::default()
    };
    let firmware = installed_firmware::TEST_FIRMWARE_VERSION;
    let run = run_kernel_with_services(&elf, firmware, 400_000, &services)
        .unwrap_or_else(|e| panic!("start the kernel: {e}"));
    let console = String::from_utf8_lossy(&run.console);
    assert_eq!(mount_results(&run), ["OK"], "{console}");
    assert!(
        console.contains("Found the system process image file"),
        "{console}"
    );
    let expected = [
        // The fragment size in the first copy of the superblock.
        // [OFW-4.93 lv2_kernel a:0x80000000002BC070-0x80000000002BC0B4]
        (160, 8),
        // The superblock [OFW-4.93 lv2_kernel a:0x80000000002CA83C-0x80000000002CA894].
        (128, 16),
        // The summaries [OFW-4.93 lv2_kernel a:0x80000000002CAD3C-0x80000000002CAD80].
        (18720, 16),
        (224, 32),
        (18752, 8),
        (18784, 8),
        (18816, 8),
        (256, 32),
        (18848, 8),
    ];
    assert_eq!(source.reads(), expected, "{console}");
}

/// Gives the kernel's own mount of `/dev_flash` the arguments of the shell's
/// mount of `/dev_hdd1`. The mount point does not change.
///
/// The kernel then mounts the device `CELL_FS_IOS:PATA1_HDD_DRIVE` with the
/// number 1 and the type `CELL_FS_FAT`, and can write to the volume
/// [OFW-4.93 lv2_kernel a:0x800000000026C92C-0x800000000026C988].
fn mount_the_cache(elf: &mut [u8]) {
    let (flash, disk) = (0x8000_0000_002E_1A80_u64, 0x8000_0000_002E_1A40_u64);
    let slot = 0x8000_0000_0035_13D8;
    patch(elf, slot, flash.to_be_bytes(), disk.to_be_bytes());
    let (read_only, writable) = (0x38E0_0001_u32, 0x38E0_0000_u32);
    let argument = 0x8000_0000_0026_C978;
    patch(
        elf,
        argument,
        read_only.to_be_bytes(),
        writable.to_be_bytes(),
    );
}

/// A region that holds only zeros.
#[derive(Debug)]
struct Unformatted;

impl SectorSource for Unformatted {
    fn identity(&self) -> [u8; 32] {
        [0; 32]
    }

    fn read(&self, _start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        sectors.fill(0);
        Ok(())
    }
}

/// The results of the mount of `volume` as `/dev_hdd1`, and the reads of the
/// volume.
fn mount_of_the_cache(volume: impl SectorSource + 'static) -> (Vec<String>, Vec<(u64, usize)>) {
    let mut elf = kernel_elf(&installed_firmware::dev_flash());
    mount_the_cache(&mut elf);
    let source = Arc::new(RecordedVolume::new(volume));
    let services = KernelServices {
        dev_hdd1: Some(source.clone()),
        ..KernelServices::default()
    };
    let firmware = installed_firmware::TEST_FIRMWARE_VERSION;
    let run = run_kernel_with_services(&elf, firmware, 400_000, &services)
        .unwrap_or_else(|e| panic!("start the kernel: {e}"));
    let console = String::from_utf8_lossy(&run.console);
    assert_eq!(run.missing_sectors, None, "{console}");
    (mount_results(&run), source.reads())
}

#[test]
fn the_kernels_fat_driver_mounts_the_cache_volume() {
    let (results, reads) = mount_of_the_cache(CacheVolume::empty());
    // The boot sector for the volume probe and for the driver, the information
    // sector, the start of the first FAT, and the root directory.
    let expected = vec![(0, 1), (0, 1), (1, 1), (32, 64), (1056, 64)];
    assert_eq!((results, reads), (vec!["OK".to_owned()], expected));
}

#[test]
fn the_kernels_fat_driver_mounts_no_unformatted_volume() {
    let (results, reads) = mount_of_the_cache(Unformatted);
    // The kernel prints one point and tries again only when its mount gives
    // 0x8001002B, at most 10 more times. The shell also tries again for this
    // result. [OFW-4.93 lv2_kernel a:0x800000000026C964-0x800000000026C9D4]
    // The run ends while the kernel still tries, so the one point and the 8
    // reads record what this run does below its step cap.
    assert_eq!((results, reads), (vec![".".to_owned()], vec![(0, 1); 8]));
}
