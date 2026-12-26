//! The decryption of one program segment from the headers and the encrypted
//! bytes alone, on SELFs with constructed keys and constructed bytes.

use aes::cipher::{BlockEncryptMut, KeyIvInit, StreamCipher};
use cellgov_ps3_abi::format::sce::{SELF_PROGRAM_TYPE_APP, SELF_PROGRAM_TYPE_LV2};

use hmac::{Hmac, Mac};
use sha1::Sha1;

use super::{decrypt_self_segment, self_segment_capability, SceError};
use crate::keys::{KeyVault, SelfClass};
use crate::test_support::synthetic_vault;

type Ctr = ctr::Ctr128BE<aes::Aes128>;

const PLAIN: u32 = 1;
const CTR: u32 = 3;
const STORED: u32 = 1;
const ZLIB: u32 = 2;

/// The offsets of the parts of the constructed headers.
const PROGRAM_ID: usize = 0x70;
const EHDR: usize = 0x90;
const PHDRS: usize = 0xD0;
const ENVELOPE: usize = 0x140;
const DIRECTORY: usize = 0x180;

/// The data-key table slots of each section: the key, the IV, the digest
/// and the digest's key.
const SLOTS: usize = 8;

/// The metadata section of one program segment.
struct Section {
    kind: u32,
    program_segment: u32,
    /// The bytes before the encryption.
    stored: Vec<u8>,
    compression: u32,
    encryption: u32,
    hashed: u32,
    /// The digest slot that the descriptor names, counted from the
    /// section's first slot. The digest is in slot 2.
    digest_slot: u32,
    payload_size: u64,
}

impl Section {
    fn of(program_segment: u32, compression: u32, stored: Vec<u8>) -> Self {
        Self {
            kind: 2,
            program_segment,
            compression,
            encryption: CTR,
            hashed: 2,
            digest_slot: 2,
            payload_size: stored.len() as u64,
            stored,
        }
    }

    fn slot(index: usize, slot: usize) -> [u8; 16] {
        [(0x10 * (index + 1) + slot) as u8; 16]
    }

    /// The encrypted bytes, for the section `index` of the directory.
    fn encrypted(&self, index: usize) -> Vec<u8> {
        let mut data = self.stored.clone();
        if self.encryption == CTR {
            Ctr::new(&Self::slot(index, 0).into(), &Self::slot(index, 1).into())
                .apply_keystream(&mut data);
        }
        data
    }
}

/// A SELF of two program segments, before the encryption of its metadata.
struct Program {
    revision: u16,
    program_type: u32,
    file_sizes: [u64; 2],
    sections: Vec<Section>,
    optional: Vec<u8>,
}

fn first_plain() -> Vec<u8> {
    (0..0x500u32).map(|n| (n % 7) as u8).collect()
}

fn second_plain() -> Vec<u8> {
    vec![0x3C; 0x25]
}

fn zlib(plain: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(plain).unwrap();
    encoder.finish().unwrap()
}

/// An optional header of the metadata.
fn optional_header(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut record = kind.to_be_bytes().to_vec();
    record.extend((body.len() as u32 + 0x10).to_be_bytes());
    record.extend([0; 8]);
    record.extend(body);
    record
}

impl Program {
    fn new() -> Self {
        Self {
            revision: 1,
            program_type: SELF_PROGRAM_TYPE_APP,
            file_sizes: [first_plain().len() as u64, second_plain().len() as u64],
            sections: vec![
                Section::of(1, STORED, second_plain()),
                Section::of(0, ZLIB, zlib(&first_plain())),
            ],
            optional: Vec::new(),
        }
    }

    fn with(change: impl FnOnce(&mut Self)) -> Self {
        let mut program = Self::new();
        change(&mut program);
        program
    }

    /// The headers, with the metadata encrypted under the synthetic vault.
    fn headers(&self) -> Vec<u8> {
        let mut directory = vec![0; 0x20];
        let slots = self.sections.len() * SLOTS;
        directory[0x0C..0x10].copy_from_slice(&(self.sections.len() as u32).to_be_bytes());
        directory[0x10..0x14].copy_from_slice(&(slots as u32).to_be_bytes());
        directory[0x14..0x18].copy_from_slice(&(self.optional.len() as u32).to_be_bytes());
        for (index, section) in self.sections.iter().enumerate() {
            let slot = (index * SLOTS) as u32;
            directory.extend(0x1000u64.to_be_bytes());
            directory.extend(section.payload_size.to_be_bytes());
            for word in [
                section.kind,
                section.program_segment,
                section.hashed,
                slot + section.digest_slot,
                section.encryption,
                slot,
                slot + 1,
                section.compression,
            ] {
                directory.extend(word.to_be_bytes());
            }
        }
        for (index, section) in self.sections.iter().enumerate() {
            let key: Vec<u8> = (4..8).flat_map(|slot| Section::slot(index, slot)).collect();
            let mut mac = Hmac::<Sha1>::new_from_slice(&key).unwrap();
            mac.update(&section.stored);
            let mut digest = mac.finalize().into_bytes().to_vec();
            digest.resize(0x20, 0);
            directory.extend((0..2).flat_map(|slot| Section::slot(index, slot)));
            directory.extend(digest);
            directory.extend(key);
        }
        directory.extend(&self.optional);

        let mut envelope = [0; 0x40];
        envelope[..0x10].fill(0xA1);
        envelope[0x20..0x30].fill(0xA2);
        Ctr::new(&[0xA1; 16].into(), &[0xA2; 16].into()).apply_keystream(&mut directory);
        let vault = synthetic_vault();
        let key = vault.self_key(SelfClass::App, 1).unwrap();
        cbc::Encryptor::<aes::Aes256>::new((&key.erk).into(), (&key.riv).into())
            .encrypt_padded_mut::<aes::cipher::block_padding::NoPadding>(&mut envelope, 0x40)
            .unwrap();

        let mut data = vec![0; DIRECTORY];
        data[..4].copy_from_slice(b"SCE\0");
        data[8..10].copy_from_slice(&self.revision.to_be_bytes());
        data[12..16].copy_from_slice(&(ENVELOPE as u32 - 0x20).to_be_bytes());
        let size = (DIRECTORY + directory.len()) as u64;
        for (at, value) in [
            (0x10, size),
            (0x28, PROGRAM_ID as u64),
            (0x30, EHDR as u64),
            (0x38, PHDRS as u64),
        ] {
            data[at..at + 8].copy_from_slice(&value.to_be_bytes());
        }
        data[PROGRAM_ID + 12..PROGRAM_ID + 16].copy_from_slice(&self.program_type.to_be_bytes());
        data[EHDR..EHDR + 5].copy_from_slice(b"\x7fELF\x02");
        data[EHDR + 0x36..EHDR + 0x3A].copy_from_slice(&[0, 0x38, 0, 2]);
        for (index, size) in self.file_sizes.iter().enumerate() {
            let at = PHDRS + index * 0x38 + 0x20;
            data[at..at + 8].copy_from_slice(&size.to_be_bytes());
        }
        data[ENVELOPE..DIRECTORY].copy_from_slice(&envelope);
        data.extend(directory);
        data
    }

    /// The result for the segment of the section `index`, from its
    /// encrypted bytes.
    fn decrypt(&self, index: usize) -> Result<Vec<u8>, SceError> {
        let section = &self.sections[index];
        let segment = section.program_segment as u16;
        let data = section.encrypted(index);
        decrypt_self_segment(&self.headers(), segment, &data, &synthetic_vault())
    }
}

#[test]
fn each_segment_decrypts_from_the_headers_and_its_own_bytes() {
    let unencrypted = Program::with(|program| program.sections[0].encryption = PLAIN);
    let other_kind = Program::with(|program| {
        let mut section = Section::of(1, STORED, second_plain());
        section.kind = 3;
        program.sections.push(section);
    });
    let rows = [
        ("a section of another kind", other_kind, 0, second_plain()),
        ("an unencrypted section", unencrypted, 0, second_plain()),
        ("the stored section", Program::new(), 0, second_plain()),
        ("the zlib section", Program::new(), 1, first_plain()),
    ];
    for (row, program, index, plain) in rows {
        let got = program.decrypt(index);
        assert_eq!(got.unwrap_or_else(|e| panic!("{row}: {e}")), plain, "{row}");
    }
}

#[test]
fn the_capability_comes_from_the_optional_header_of_kind_1() {
    let body: [u8; 0x20] = std::array::from_fn(|n| n as u8);
    let other = optional_header(2, &[0x77; 0x30]);
    let headers_with =
        |optional: Vec<u8>| Program::with(|program| program.optional = optional).headers();
    let both = [other.clone(), optional_header(1, &body)].concat();
    let short = optional_header(1, &body[..0x1F]);
    // The counter mode cipher keeps a flipped bit in its place. This one
    // gives optional headers of 0x10 bytes to a directory that has none.
    let mut past = Program::new().headers();
    past[DIRECTORY + 0x17] ^= 0x10;
    // An error is the name of the header that is out of range.
    let rows = [
        ("kind 1 after kind 2", headers_with(both), Ok(Some(body))),
        (
            "kind 1 one byte short",
            headers_with(short),
            Err("SCE metadata capability header"),
        ),
        ("kind 2 only", headers_with(other), Ok(None)),
        ("no optional header", headers_with(Vec::new()), Ok(None)),
        (
            "optional headers past the directory",
            past,
            Err("SCE metadata optional headers"),
        ),
    ];
    for (row, headers, expected) in rows {
        let got = match self_segment_capability(&headers, 0, &synthetic_vault()) {
            Ok(capability) => Ok(capability),
            Err(SceError::HeaderOffsetOutOfRange { what }) => Err(what),
            Err(other) => panic!("{row}: {other}"),
        };
        assert_eq!(got, expected, "{row}");
    }
}

#[test]
fn a_segment_that_fails_a_check_is_named() {
    let changed = |change: fn(&mut Section)| {
        Program::with(|program| change(&mut program.sections[0])).decrypt(0)
    };
    let program = |change: fn(&mut Program)| Program::with(change).decrypt(0);
    let damaged = |segment_byte: usize| {
        let program = Program::new();
        let mut data = program.sections[1].encrypted(1);
        data[segment_byte] ^= 1;
        decrypt_self_segment(&program.headers(), 0, &data, &synthetic_vault())
    };
    let last = Program::new().sections[1].stored.len() - 1;
    let short = {
        let data = Program::new().sections[0].encrypted(0);
        let headers = Program::new().headers();
        decrypt_self_segment(&headers, 1, &data[1..], &synthetic_vault())
    };
    let past = decrypt_self_segment(&Program::new().headers(), 2, &[], &synthetic_vault());
    let keyless = {
        let vault = KeyVault::empty();
        decrypt_self_segment(&Program::new().headers(), 1, &[], &vault)
    };
    const DIGEST: &str = "SCE: program segment 0 does not match its digest";
    let rows = [
        ("a changed first byte", damaged(0), DIGEST),
        ("a changed last byte", damaged(last), DIGEST),
        (
            "a compression of kind 3",
            changed(|section| section.compression = 3),
            "SCE: section 0 has unknown compression_kind 3 (expected 1=none or 2=zlib)",
        ),
        (
            "a debug revision",
            program(|program| program.revision = 0x8001),
            "SCE: SELF is flagged debug/fself (revision_flags=0x8001); unencrypted SELFs are not in scope for the decrypt paths",
        ),
        (
            // The table has 16 slots, and the digest and its key take 6.
            "a digest slot past the table",
            changed(|section| section.digest_slot = 11),
            "SCE: the digest slots of program segment 1 pass the data-key table",
        ),
        (
            "a program of the LV2 type",
            program(|program| program.program_type = SELF_PROGRAM_TYPE_LV2),
            "SCE: SELF has program type 3, not the type of an application",
        ),
        (
            "a segment index past e_phnum",
            past,
            "SCE: program segment index 2 >= e_phnum 2",
        ),
        (
            "a segment one byte short",
            short,
            "SCE: program segment 1 has 36 encrypted bytes, and its metadata gives 37",
        ),
        (
            "a size that differs from p_filesz",
            program(|program| program.file_sizes[1] = 0x26),
            "SCE: section for program segment 1 has 37 bytes but phdr p_filesz is 38",
        ),
        (
            "a vault with no key",
            keyless,
            "SCE: no APP key configured for SELF revision 0x0001; check `cellgov keys show`",
        ),
        (
            "a zlib section that inflates past p_filesz",
            Program::with(|program| program.file_sizes[0] -= 1).decrypt(1),
            "SCE: section 1 inflates past program segment 0 p_filesz 1279",
        ),
        (
            "an encryption of kind 2",
            changed(|section| section.encryption = 2),
            "SCE: section 0 has unknown encryption_kind 2 (expected 1=plain or 3=aes128-ctr)",
        ),
        (
            "no digest",
            changed(|section| section.hashed = 1),
            "SCE: the metadata gives no digest for program segment 1",
        ),
        (
            "no section for the segment",
            changed(|section| section.kind = 3),
            "SCE: the metadata does not hold one section for program segment 1",
        ),
        (
            "two sections for the segment",
            program(|program| program.sections[1].program_segment = 1),
            "SCE: the metadata does not hold one section for program segment 1",
        ),
    ];
    for (row, result, text) in rows {
        assert_eq!(result.expect_err(row).to_string(), text, "{row}");
    }
}

#[test]
fn an_npdrm_program_is_named_before_any_key_is_used() {
    let headers = crate::test_support::build_npdrm_eboot_header(3, "XX0000-TEST00000_00-0");
    let error = self_segment_capability(&headers, 0, &KeyVault::empty()).unwrap_err();
    assert!(
        matches!(error, SceError::NpdrmUnderAppOnlyPolicy { license: 3, .. }),
        "{error:?}"
    );
}
