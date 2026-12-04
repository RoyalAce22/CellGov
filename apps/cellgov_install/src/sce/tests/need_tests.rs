//! The short-buffer refusal of the plaintext SCE header readers: each
//! names its structure and the exact byte count it needs.

use super::*;

/// `len` bytes that open with the SCE magic.
fn sce_prefix(len: usize) -> Vec<u8> {
    let mut data = vec![0u8; len];
    data[0..4].copy_from_slice(&SCE_MAGIC_U32.to_be_bytes());
    data
}

#[test]
fn need_accepts_exactly_the_bytes_it_names_and_refuses_one_fewer() {
    assert!(need(&[0u8; 8], 8, "eight").is_ok());
    assert!(matches!(
        need(&[0u8; 7], 8, "eight"),
        Err(SceError::TooSmall {
            what: "eight",
            got: 7,
            need: 8
        })
    ));
}

#[test]
fn both_program_identification_readers_refuse_a_short_extended_header_alike() {
    let data = sce_prefix(0x2F);
    for err in [
        parse_program_authority_id(&data).unwrap_err(),
        parse_program_identification(&data).unwrap_err(),
    ] {
        assert!(
            matches!(
                err,
                SceError::TooSmall {
                    what: "SELF extended header",
                    got: 0x2F,
                    need: 0x30
                }
            ),
            "got {err:?}"
        );
    }
}

#[cfg(feature = "decrypt")]
#[test]
fn the_inner_elf_reader_refuses_an_extended_header_one_byte_short() {
    let err = super::super::elf::assemble_elf_from_sections(&sce_prefix(0x67), &[]).unwrap_err();
    assert!(
        matches!(
            err,
            SceError::TooSmall {
                what: "SELF extended header",
                got: 0x67,
                need: 0x68
            }
        ),
        "got {err:?}"
    );
}

#[test]
fn the_supplemental_chain_reader_refuses_a_header_short_of_its_size_word() {
    let err = parse_control_flags1(&sce_prefix(0x67)).unwrap_err();
    assert!(
        matches!(
            err,
            SceError::TooSmall {
                what: "SELF extended header",
                got: 0x67,
                need: 0x68
            }
        ),
        "got {err:?}"
    );
}
