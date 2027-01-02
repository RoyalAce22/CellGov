//! Boot-family use of a resolved composition.

use std::path::PathBuf;

use super::*;
use cellgov_boot::compose::{FirmwareChoice, GameChoice};
use cellgov_install::store::inventory::FirmwareEntry;
use cellgov_install::store::select::{FirmwareSelectedBy, ManagedFirmware};

fn managed(entry_dir: &str) -> BootComposition {
    BootComposition {
        firmware: FirmwareChoice::Managed(Box::new(ManagedFirmware {
            entry: FirmwareEntry {
                version: "4.93".to_string(),
                entry_dir: PathBuf::from(entry_dir),
                pup_sha256: "0".repeat(64),
                core_os: None,
            },
            selected_by: FirmwareSelectedBy::Named,
        })),
        game: GameChoice::Unstored,
        mounts: Vec::new(),
        eboot_dirs: Vec::new(),
        understated_firmware: Vec::new(),
        identity: cellgov_compare::RunIdentity::default(),
    }
}

#[test]
fn a_managed_firmware_resolves_its_modules_under_the_entrys_dev_flash() {
    let dir = firmware_module_dir(&managed("store/firmware/4.93")).expect("managed has modules");
    assert_eq!(
        PathBuf::from(dir.expect("firmware module directory resolves")),
        PathBuf::from("store/firmware/4.93")
            .join("dev_flash")
            .join("sys")
            .join("external"),
    );
}

#[test]
fn an_unmanaged_tree_is_passed_through_as_the_module_directory() {
    let mut composition = managed("unused");
    composition.firmware = FirmwareChoice::Unmanaged {
        dir: PathBuf::from("elsewhere/sys/external"),
    };
    assert_eq!(
        firmware_module_dir(&composition)
            .expect("firmware module directory resolves")
            .as_deref(),
        Some("elsewhere/sys/external")
    );
}

#[test]
fn a_firmware_free_boot_names_no_module_directory() {
    let mut composition = managed("unused");
    composition.firmware = FirmwareChoice::None;
    assert_eq!(
        firmware_module_dir(&composition).expect("firmware-free composition resolves"),
        None
    );
}
