//! Loads each program segment of the installed 4.93 SELFs through the
//! segment service, as the kernel requests it, and compares the bytes with
//! the plain file that the decryption of the whole SELF gives. Also holds the
//! capability of each SELF against the kernel's checks.
//!
//! Requires:
//! - the `installed-firmware-tests` feature;
//! - an installed 4.93 entry;
//! - the operator's key vault.
//!
//! No assertion prints a byte of a program.

use std::path::{Path, PathBuf};

use cellgov_boot::compose::FirmwareChoice;
use cellgov_boot::kernel::{kernel_of_record, KernelImage, SelfSegmentService};
use cellgov_boot::KeyVaultSource;
use cellgov_install::keys::{KeyVault, KeyVaultError};
use cellgov_install::self_image::{is_sce_wrapped, to_plaintext_elf, KeyPolicy};
use cellgov_install::store::inventory::StoreInventory;
use cellgov_install::store::select::select_firmware;
use cellgov_install::store::DEFAULT_VFS_ROOT;
use cellgov_lv1::{SegmentRefusal, SegmentRequest, SegmentService};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::format::sce::{
    SCE_CAPABILITY_SIZE, SCE_SUPPLEMENTAL_KIND_PLAINTEXT_CAPABILITY,
};
use cellgov_ps3_abi::lv1::spe::segment_request::{
    SEGMENT_PARAMETER_BYTES, SEGMENT_PARAMETER_INDEX,
};

#[path = "common/installed_firmware.rs"]
mod installed_firmware;

/// The first program that the kernel loads, below `dev_flash`.
const FIRST_PROGRAM: &str = "sys/internal/sys_init_osd.self";

struct OperatorVault(KeyVault);

impl KeyVaultSource for OperatorVault {
    fn vault_for(&self, _bytes: &[u8]) -> Result<&KeyVault, &KeyVaultError> {
        Ok(&self.0)
    }
}

fn operator_vault() -> KeyVault {
    let store = installed_firmware::workspace_root().join(DEFAULT_VFS_ROOT);
    // The error stays unprinted: a test log shows nothing of the operator's
    // vault, and the command that the message names gives the reason.
    KeyVault::load_for_vfs(&store).unwrap_or_else(|_| {
        panic!(
            "the key vault for {} did not load; `cellgov keys show` says why",
            store.display()
        )
    })
}

/// Adds each file below `directory` to `files`.
fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|e| panic!("list {}: {e}", directory.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn doubleword(bytes: &[u8], at: usize) -> usize {
    let bytes = bytes[at..].first_chunk().expect("a doubleword");
    u64::from_be_bytes(*bytes) as usize
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(*bytes[at..].first_chunk().expect("a word"))
}

/// One encrypted segment of a SELF: the request for it, its encrypted bytes
/// and its place in the plain file.
struct Segment<'a> {
    request: SegmentRequest,
    encrypted: &'a [u8],
    plain: std::ops::Range<usize>,
}

/// The segments of `file` that the segment information table marks
/// encrypted. Each entry of the table has 32 bytes: the offset, the size,
/// and at +28 the mark, 1 for an encrypted segment.
fn encrypted_segments(file: &[u8]) -> Vec<Segment<'_>> {
    let header = &file[..doubleword(file, 0x10)];
    let ehdr = doubleword(file, 0x30);
    let phdrs = doubleword(file, 0x38);
    let information = doubleword(file, 0x48);
    let count = word(file, ehdr + 0x38) >> 16;
    let request = |index: u32| {
        let mut parameters = [0; SEGMENT_PARAMETER_BYTES];
        parameters[SEGMENT_PARAMETER_INDEX..SEGMENT_PARAMETER_INDEX + 8]
            .copy_from_slice(&u64::from(index).to_be_bytes());
        SegmentRequest::new(parameters, header.to_vec())
    };
    (0..count)
        .filter(|&index| word(file, information + index as usize * 32 + 28) == 1)
        .map(|index| {
            let entry = information + index as usize * 32;
            let phdr = phdrs + index as usize * 56;
            let start = doubleword(file, phdr + 8);
            Segment {
                request: request(index),
                encrypted: &file[doubleword(file, entry)..][..doubleword(file, entry + 8)],
                plain: start..start + doubleword(file, phdr + 32),
            }
        })
        .collect()
}

/// Each SELF of the installed `dev_flash` that has an encrypted segment.
fn encrypted_selfs() -> Vec<(PathBuf, Vec<u8>)> {
    let mut paths = Vec::new();
    collect(&installed_firmware::dev_flash(), &mut paths);
    paths
        .into_iter()
        .map(|path| {
            let file =
                std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            (path, file)
        })
        // A SELF has the category 1.
        .filter(|(_, file)| is_sce_wrapped(file) && word(file, 8) & 0xFFFF == 1)
        .filter(|(_, file)| !encrypted_segments(file).is_empty())
        .collect()
}

/// The 32 bytes that the doubleword at `slot` of the installed 4.93 kernel
/// points to.
fn kernel_mask(memory: &GuestMemory, slot: u64) -> [u8; SCE_CAPABILITY_SIZE] {
    let read = |at, len| {
        let range = ByteRange::new(GuestAddr::new(at), len).expect("a range");
        memory.read(range).expect("kernel memory").into_owned()
    };
    let at = u64::from_be_bytes(*read(slot, 8).first_chunk().expect("a doubleword"));
    *read(at, 32).first_chunk().expect("a mask")
}

fn installed_kernel(vault: KeyVault) -> KernelImage {
    let store = installed_firmware::workspace_root().join(DEFAULT_VFS_ROOT);
    let inventory = StoreInventory::read(&store).unwrap_or_else(|e| panic!("the store: {e}"));
    let version = Some(installed_firmware::TEST_FIRMWARE_VERSION);
    let managed =
        select_firmware(&inventory, version, None).unwrap_or_else(|e| panic!("the firmware: {e}"));
    let firmware = FirmwareChoice::Managed(Box::new(managed));
    kernel_of_record(&firmware, &OperatorVault(vault))
        .unwrap_or_else(|e| panic!("the kernel: {e}"))
        .image
}

/// The kernel's slot of the mask of the bits that it refuses in the record
/// [OFW-4.93 lv2_kernel a:0x800000000005A74C-0x800000000005A87C].
const REFUSED_BITS: u64 = 0x8000_0000_0034_95D8;

/// The kernel's slot of the mask of the origin bits in the record
/// [OFW-4.93 lv2_kernel a:0x8000000000003F34-0x8000000000003F4C].
const ORIGIN_BITS: u64 = 0x8000_0000_0034_7C40;

/// The origin of a SELF in a file of the flash
/// [OFW-4.93 lv2_kernel a:0x800000000004FD7C-0x800000000004FD80].
const ORIGIN_OF_A_FLASH_FILE: usize = 0x2_0000;

#[test]
fn each_capability_passes_the_checks_that_the_kernel_makes_on_the_record() {
    let vault = operator_vault();
    let service = SelfSegmentService::new(&OperatorVault(vault.clone()))
        .unwrap_or_else(|e| panic!("the service: {e}"));
    let kernel = installed_kernel(vault);
    let refused = kernel_mask(&kernel.mem, REFUSED_BITS);
    assert!(
        refused != [0; SCE_CAPABILITY_SIZE],
        "the mask refuses no bit"
    );
    let origins = doubleword(&kernel_mask(&kernel.mem, ORIGIN_BITS), 24);
    let origins_of = |capability: &[u8]| doubleword(capability, 24) & origins;

    let (mut with_origin, mut found_first) = (0, false);
    for (path, file) in encrypted_selfs() {
        let name = path.display();
        let request = &encrypted_segments(&file)[0].request;
        let start = service
            .start(request)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let capability = start.capability.unwrap_or_else(|| panic!("{name}: none"));
        let has_refused_bit = capability.iter().zip(&refused).any(|(c, r)| c & r != 0);
        assert!(!has_refused_bit, "{name}: a bit that the kernel refuses");
        let origin = origins_of(&capability);
        assert!(
            origin == 0 || origin & ORIGIN_OF_A_FLASH_FILE != 0,
            "{name}: the kernel refuses its origin"
        );
        with_origin += usize::from(origin != 0);
        if path.ends_with(FIRST_PROGRAM) {
            assert!(origin != 0, "{name}: no origin");
            found_first = true;
        }

        // The supplemental headers start with the one of the plain
        // capability, which holds it at +16.
        let supplemental = &file[doubleword(&file, 0x58)..];
        let kind = SCE_SUPPLEMENTAL_KIND_PLAINTEXT_CAPABILITY;
        assert_eq!(word(supplemental, 0), kind, "{name}");
        let plain = &supplemental[16..][..SCE_CAPABILITY_SIZE];
        assert!(origins_of(plain) == 0, "{name}: a plain origin");
    }
    assert!(with_origin > 200, "{with_origin} SELFs name an origin");
    assert!(found_first, "{FIRST_PROGRAM} was not read");
}

#[test]
fn the_service_gives_the_bytes_of_the_plain_file_for_each_encrypted_segment() {
    let vault = operator_vault();
    let service = SelfSegmentService::new(&OperatorVault(vault.clone()))
        .unwrap_or_else(|e| panic!("the service: {e}"));
    let (mut segments, mut found_first) = (0, false);
    for (path, file) in encrypted_selfs() {
        let name = path.display();
        let plain = to_plaintext_elf(&file, &vault, KeyPolicy::AppOnly)
            .unwrap_or_else(|e| panic!("decrypt {name}: {e}"));
        for segment in encrypted_segments(&file) {
            let index = segment.request.segment();
            let bytes = service
                .plain_bytes(&segment.request, segment.encrypted)
                .unwrap_or_else(|e| panic!("{name}, segment {index}: {e}"));
            assert!(
                bytes == plain[segment.plain.clone()],
                "{name}, segment {index}: the bytes differ from the plain file"
            );
            assert_eq!(
                segment.request.plain_len(),
                Some(bytes.len() as u64),
                "{name}"
            );
            segments += 1;
            found_first |= path.ends_with(FIRST_PROGRAM);
        }
    }
    assert!(segments > 1000, "{segments} segments");
    assert!(found_first, "{FIRST_PROGRAM} was not read");
}

#[test]
fn the_service_refuses_a_changed_segment_and_a_vault_with_no_key() {
    let path = installed_firmware::dev_flash().join(FIRST_PROGRAM);
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let service = |vault| {
        SelfSegmentService::new(&OperatorVault(vault)).unwrap_or_else(|e| panic!("service: {e}"))
    };
    let segments = encrypted_segments(&file);
    let segment = segments.first().expect("an encrypted segment");
    let refused = service(KeyVault::empty()).start(&segment.request).err();
    assert_eq!(refused, Some(SegmentRefusal::NoKey));

    let service = service(operator_vault());
    let mut changed = segment.encrypted.to_vec();
    let last = changed.last_mut().expect("an encrypted byte");
    *last ^= 1;
    let refused = service.plain_bytes(&segment.request, &changed).err();
    let what = "the digest of the segment";
    assert_eq!(refused, Some(SegmentRefusal::Damaged { what }));
}
