//! Gives a `/dev_hdd0` volume to the UFS driver of the installed 4.93
//! kernel.
//!
//! Requires:
//! - the `installed-firmware-tests` feature;
//! - an installed 4.93 entry with its kernel.

use std::sync::Arc;

use cellgov_boot::kernel::{run_kernel_with_services, DiskVolume, KernelServices};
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
/// [OFW-4.93 lv2_kernel a:0x80000000002A0020]. The question whether the disk
/// has sectors of 4096 bytes [OFW-4.93 lv2_kernel a:0x80000000002A6A78] gets
/// the answer no, because the hypervisor does not model the drive's
/// identification.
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
    let instructions = [
        (0x8000_0000_0026_C944, 0x3920_0001_u32, 0x3920_0000_u32),
        (0x8000_0000_002A_6A78, 0x7D80_0026, 0x3860_0000),
        (0x8000_0000_002A_6A7C, 0xF821_FCD1, 0x4E80_0020),
    ];
    for (address, old, new) in instructions {
        patch(elf, address, old.to_be_bytes(), new.to_be_bytes());
    }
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
    // The kernel prints the first line after the mount returns, and the second
    // one after it reads the start of the program.
    assert_eq!(mount_results(&run), ["OK"], "{console}");
    assert!(
        console.contains("Found the system process image file"),
        "{console}"
    );
    // The volume has its first data at the fragment 2340, the sector 18720.
    let expected = [
        // The fragment size in the first copy of the superblock.
        // [OFW-4.93 lv2_kernel a:0x80000000002BC070-0x80000000002BC0B4]
        (160, 8),
        // The superblock [OFW-4.93 lv2_kernel a:0x80000000002CA83C-0x80000000002CA894].
        (128, 16),
        // The summaries [OFW-4.93 lv2_kernel a:0x80000000002CAD3C-0x80000000002CAD80].
        (18720, 16),
        // The first block of inodes, then the root, `sys` and `internal`.
        (224, 32),
        (18752, 8),
        (18784, 8),
        (18816, 8),
        // The second block of inodes, and the program.
        (256, 32),
        (18848, 8),
    ];
    assert_eq!(source.reads(), expected, "{console}");
}
