use super::*;

use std::path::{Path, PathBuf};

fn view() -> StoreView {
    StoreView {
        root: PathBuf::from("vfs"),
        inventory: cellgov_install::store::inventory::StoreInventory::read(Path::new(
            "no-such-store-root",
        ))
        .expect("an absent root reads as an empty store"),
        registry: cellgov_boot::manifest::TitleRegistry::default(),
        fixtures: PathBuf::from("no-such-fixtures"),
    }
}

#[test]
fn a_module_with_no_image_reports_the_reason_and_no_found_hash() {
    // The firmware manifest records the hash of the decrypted module.
    let rendered = module_fault_doc(
        &view(),
        &ModuleFault {
            path: PathBuf::from("vfs").join("firmware/4.91/dev_flash/sys/external/liblv2.sprx"),
            kind: ModuleDivergence::NoImage {
                reason: "no key for revision 0x0001".to_string(),
            },
        },
    );
    assert_eq!(rendered.kind, "no-image");
    assert!(rendered.found.is_none() && rendered.expected.is_none());
    assert_eq!(
        rendered.reason.as_deref(),
        Some("no key for revision 0x0001")
    );
}
