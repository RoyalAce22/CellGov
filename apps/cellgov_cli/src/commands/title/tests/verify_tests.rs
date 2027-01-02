use super::*;

use std::path::PathBuf;

use cellgov_install::manifest::Sha256 as HexSha256;

fn hash(byte: u8) -> HexSha256 {
    HexSha256([byte; 32])
}

fn view() -> StoreView {
    StoreView {
        root: PathBuf::from("vfs"),
        inventory: cellgov_install::store::inventory::StoreInventory::read(std::path::Path::new(
            "no-such-store-root",
        ))
        .expect("an absent root reads as an empty store"),
        registry: cellgov_boot::manifest::TitleRegistry::default(),
        fixtures: PathBuf::from("no-such-fixtures"),
    }
}

#[test]
fn a_missing_file_carries_no_hash_to_compare() {
    let rendered = divergence_doc(
        &view(),
        &Divergence {
            path: PathBuf::from("vfs").join("dev_hdd0/game/TEST00000/PARAM.SFO"),
            kind: DivergenceKind::Missing,
        },
    );
    assert_eq!(rendered.kind, "missing");
    assert_eq!(rendered.path, "dev_hdd0/game/TEST00000/PARAM.SFO");
    assert!(rendered.expected.is_none() && rendered.found.is_none());
}

#[test]
fn a_modified_file_carries_both_hashes() {
    let rendered = divergence_doc(
        &view(),
        &Divergence {
            path: PathBuf::from("vfs").join("EBOOT.BIN"),
            kind: DivergenceKind::Modified {
                expected: hash(0xaa),
                found: hash(0xbb),
            },
        },
    );
    assert_eq!(rendered.kind, "modified");
    assert_eq!(
        rendered.expected.as_deref(),
        Some(hash(0xaa).to_hex()).as_deref()
    );
    assert_eq!(
        rendered.found.as_deref(),
        Some(hash(0xbb).to_hex()).as_deref()
    );
}
