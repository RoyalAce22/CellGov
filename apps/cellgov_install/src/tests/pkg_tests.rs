//! Retail PKG header validation, CTR extraction, and rejection of
//! debug / non-PS3 / out-of-bounds packages.

use super::*;
#[cfg(feature = "decrypt")]
use crate::keys::KeyVault;
#[cfg(feature = "decrypt")]
use crate::test_support::{align16, build_pkg, pkg_dir, pkg_file, wrap_region};

#[cfg(feature = "decrypt")]
fn keys() -> KeyVault {
    crate::test_support::synthetic_vault()
}

#[cfg(feature = "decrypt")]
const TEST_KLIC: [u8; 16] = [
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF, 0x00,
];

#[cfg(feature = "decrypt")]
fn find<'a>(archive: &'a PkgArchive, name: &str) -> Option<&'a PkgFile> {
    archive.files.iter().find(|f| f.name == name)
}

#[cfg(feature = "decrypt")]
#[test]
fn extract_round_trips_files_and_dirs() {
    let eboot = b"\x53\x43\x45\x00 fake encrypted eboot bytes ........";
    let sfo = b"\x00PSF fake param sfo blob";
    let pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[
            pkg_file("PARAM.SFO", 3, sfo),
            pkg_dir("USRDIR"),
            pkg_file("USRDIR/EBOOT.BIN", 1, eboot),
        ],
    );

    let archive = extract(&pkg, &keys()).expect("well-formed PKG extracts");
    assert_eq!(archive.header.content_id, "NPUA80001");
    assert_eq!(archive.header.klicensee, TEST_KLIC);

    let sfo_file = find(&archive, "PARAM.SFO").expect("PARAM.SFO present");
    assert_eq!(sfo_file.kind, PkgEntryKind::File);
    assert_eq!(archive.file_data(sfo_file), sfo);

    let dir = find(&archive, "USRDIR").expect("USRDIR present");
    assert_eq!(dir.kind, PkgEntryKind::Directory);
    assert!(archive.file_data(dir).is_empty());

    let eboot_file = find(&archive, "USRDIR/EBOOT.BIN").expect("EBOOT present");
    assert_eq!(eboot_file.kind, PkgEntryKind::File);
    assert_eq!(
        archive.file_data(eboot_file),
        eboot,
        "EBOOT bytes survive CTR round-trip"
    );
}

#[cfg(feature = "decrypt")]
#[test]
fn skips_edat_and_sdat_items() {
    let pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[
            pkg_file("PARAM.SFO", 3, b"sfo"),
            pkg_file("USRDIR/DATA.EDAT", 2, b"edat-bytes"),
            pkg_file("USRDIR/SAVE.SDAT", 9, b"sdat-bytes"),
        ],
    );
    let archive = extract(&pkg, &keys()).expect("extract");
    assert!(find(&archive, "PARAM.SFO").is_some());
    assert!(find(&archive, "USRDIR/DATA.EDAT").is_none(), "EDAT skipped");
    assert!(find(&archive, "USRDIR/SAVE.SDAT").is_none(), "SDAT skipped");
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_bad_magic() {
    let mut pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    pkg[1] ^= 0xFF;
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::BadMagic(_)
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_debug_package() {
    let mut pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    pkg[0x04..0x06].copy_from_slice(&PKG_TYPE_DEBUG.to_be_bytes());
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::DebugPackage
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_non_ps3_platform() {
    let mut pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    pkg[0x06..0x08].copy_from_slice(&2u16.to_be_bytes());
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::NonPs3Platform(2)
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_pkg_size_over_file_length() {
    let mut pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    let bogus = (pkg.len() as u64) + 0x1000;
    pkg[0x18..0x20].copy_from_slice(&bogus.to_be_bytes());
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::SizeMismatch { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_data_region_escaping_pkg_size() {
    let mut pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    // data_size far larger than pkg_size permits.
    pkg[0x28..0x30].copy_from_slice(&0xFFFF_FFFFu64.to_be_bytes());
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::DataRegionOutOfBounds { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_name_too_long() {
    // Hand-build a one-entry region with name_size > MAX_NAME_LEN.
    let mut region = vec![0u8; 0x20];
    let name_off = 0x20u32;
    let name_size = MAX_NAME_LEN + 1;
    region[0..4].copy_from_slice(&name_off.to_be_bytes());
    region[4..8].copy_from_slice(&name_size.to_be_bytes());
    region[24..28].copy_from_slice(&3u32.to_be_bytes());
    region.resize(0x20 + name_size as usize, b'A');
    let pkg = wrap_region(&keys(), &TEST_KLIC, "NPUA80001", 1, &region);
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::NameTooLong { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_name_escaping_region() {
    let mut region = vec![0u8; 0x20];
    region[0..4].copy_from_slice(&0xFFFFu32.to_be_bytes()); // name_offset
    region[4..8].copy_from_slice(&4u32.to_be_bytes()); // name_size
    region[24..28].copy_from_slice(&3u32.to_be_bytes());
    let pkg = wrap_region(&keys(), &TEST_KLIC, "NPUA80001", 1, &region);
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::NameOutOfBounds { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_file_data_escaping_region() {
    // One entry: a valid name, but file_offset/size run off the region.
    let name = b"A.BIN";
    let mut region = vec![0u8; 0x20];
    let name_off = 0x20u32;
    region[0..4].copy_from_slice(&name_off.to_be_bytes());
    region[4..8].copy_from_slice(&(name.len() as u32).to_be_bytes());
    region[8..16].copy_from_slice(&0xFFFFu64.to_be_bytes()); // file_offset
    region[16..24].copy_from_slice(&0x100u64.to_be_bytes()); // file_size
    region[24..28].copy_from_slice(&3u32.to_be_bytes());
    region.extend_from_slice(name);
    region.resize(align16(region.len()), 0);
    let pkg = wrap_region(&keys(), &TEST_KLIC, "NPUA80001", 1, &region);
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::FileDataOutOfBounds { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn rejects_unsafe_traversal_name() {
    let pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("../escape.bin", 3, b"x")],
    );
    assert!(matches!(
        extract(&pkg, &keys()).unwrap_err(),
        PkgError::UnsafePath { .. }
    ));
}

#[test]
fn rejects_too_small() {
    assert!(matches!(
        parse_header(&[0u8; 0x10]).unwrap_err(),
        PkgError::TooSmall { .. }
    ));
}

#[cfg(feature = "decrypt")]
#[test]
fn extract_on_an_empty_vault_refuses_naming_the_pkg_key_slot() {
    let pkg = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("PARAM.SFO", 3, b"x")],
    );
    let err = extract(&pkg, &KeyVault::empty()).unwrap_err();
    assert!(
        matches!(
            err,
            PkgError::Keys(crate::keys::KeyVaultError::MissingSlot {
                slot: crate::keys::Slot::PkgAes
            })
        ),
        "got {err:?}"
    );
    assert!(err.to_string().contains("pkg_aes"), "{err}");
}

#[cfg(feature = "decrypt")]
/// Hand-build a one-file region: entry table, 16-aligned name, then
/// `data` placed at `file_offset` with the given `file_size` and NO
/// trailing alignment pad, so the region ends where the data does.
fn one_file_region(name: &[u8], data: &[u8], file_size: u64) -> Vec<u8> {
    let mut region = vec![0u8; 0x20];
    let name_off = 0x20u32;
    region[0..4].copy_from_slice(&name_off.to_be_bytes());
    region[4..8].copy_from_slice(&(name.len() as u32).to_be_bytes());
    region[24..28].copy_from_slice(&3u32.to_be_bytes());
    region.extend_from_slice(name);
    region.resize(align16(region.len()), 0);
    let file_off = region.len() as u64;
    region[8..16].copy_from_slice(&file_off.to_be_bytes());
    region[16..24].copy_from_slice(&file_size.to_be_bytes());
    region.extend_from_slice(data);
    region
}

#[cfg(feature = "decrypt")]
#[test]
fn file_ending_exactly_at_region_end_resolves() {
    let data = b"tailend";
    let region = one_file_region(b"T.BIN", data, data.len() as u64);
    assert_eq!(region.len() % 16, 7, "region end is left unaligned");
    let pkg = wrap_region(&keys(), &TEST_KLIC, "NPUA80001", 1, &region);

    let archive = extract(&pkg, &keys()).expect("file ending at region end extracts");
    let file = find(&archive, "T.BIN").expect("T.BIN present");
    assert_eq!(archive.file_data(file), data);
}

#[cfg(feature = "decrypt")]
#[test]
fn zero_length_file_at_region_end_resolves_empty() {
    let region = one_file_region(b"Z.BIN", b"", 0);
    let pkg = wrap_region(&keys(), &TEST_KLIC, "NPUA80001", 1, &region);

    let archive = extract(&pkg, &keys()).expect("zero-length file extracts");
    let file = find(&archive, "Z.BIN").expect("Z.BIN present");
    assert_eq!(file.kind, PkgEntryKind::File);
    assert!(archive.file_data(file).is_empty());
}

#[cfg(feature = "decrypt")]
#[test]
#[should_panic(expected = "invariant: extract bounds-proved every item range")]
fn file_data_from_a_foreign_archive_that_escapes_the_region_panics() {
    let big = build_pkg(
        &keys(),
        &TEST_KLIC,
        "NPUA80001",
        &[pkg_file("BIG.BIN", 3, &[0xAAu8; 64])],
    );
    let small = build_pkg(&keys(), &TEST_KLIC, "NPUA80002", &[pkg_file("S", 3, b"s")]);
    let big_archive = extract(&big, &keys()).expect("big extracts");
    let small_archive = extract(&small, &keys()).expect("small extracts");
    let foreign = find(&big_archive, "BIG.BIN").expect("BIG.BIN present");

    let _ = small_archive.file_data(foreign);
}
