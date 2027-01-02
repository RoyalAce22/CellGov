//! The owner of a companion controller's register file: the HCCA bytes
//! that a running controller writes, while two words name the HCCA.

use cellgov_mem::{ByteRange, GuestAddr, OwnedBytes, RegisterWord};

use super::{owned, INITIAL, OWNED, WORDS};

const HCCA: u64 = 0x0012_3400;

fn naming(hcca: u64) -> [RegisterWord; WORDS] {
    let mut words = INITIAL;
    words[OWNED] = RegisterWord::known((hcca >> 32) as u32);
    words[OWNED + 1] = RegisterWord::known(hcca as u32);
    words
}

/// The owned bytes from HccaFrameNumber to the end of the reserved area.
///
/// [OHCI p:34 s:4.4.1] HccaFrameNumber is at 80h, and the 116 bytes reserved for HC are at 88h, so the area ends at FCh.
const OWNED_BYTES: u64 = 0xFC - 0x80;

fn at(start: u64) -> OwnedBytes {
    OwnedBytes::Range(ByteRange::new(GuestAddr::new(start), OWNED_BYTES).unwrap())
}

#[test]
fn a_declared_file_owns_no_byte() {
    assert_eq!(owned(&INITIAL), OwnedBytes::Nothing);
}

#[test]
fn the_named_hcca_gives_its_frame_number_done_head_and_reserved_bytes() {
    assert_eq!(owned(&naming(HCCA)), at(HCCA + 0x80));
    let high = 0x1_0000_0000 | HCCA;
    assert_eq!(owned(&naming(high)), at(high + 0x80));
    // [OHCI p:117 s:7.2.1] HCD reads and writes the HCCA base address, whose reset value is 0h.
    assert_eq!(owned(&naming(0)), at(0x80));
}

#[test]
fn an_owned_range_word_with_an_unknown_bit_gives_unnamed_bytes() {
    for at in [OWNED, OWNED + 1] {
        let mut words = naming(HCCA);
        words[at].known &= !1;
        words[at].value &= !1;
        assert_eq!(owned(&words), OwnedBytes::Unnamed, "word {at}");
    }
}

#[test]
fn one_known_owned_range_word_beside_an_unknown_one_gives_unnamed_bytes() {
    for at in [OWNED, OWNED + 1] {
        let mut words = naming(HCCA);
        words[at] = RegisterWord::UNKNOWN;
        assert_eq!(owned(&words), OwnedBytes::Unnamed, "word {at}");
    }
}

#[test]
fn an_hcca_whose_owned_bytes_pass_the_top_of_the_address_space_gives_unnamed_bytes() {
    assert_eq!(owned(&naming(u64::MAX - 0x40)), OwnedBytes::Unnamed);
}

#[test]
fn owned_bytes_that_end_at_the_top_of_the_address_space_are_named_and_one_more_byte_is_unnamed() {
    let top = u64::MAX - 0xFC;
    assert_eq!(owned(&naming(top)), at(top + 0x80));
    assert_eq!(owned(&naming(top + 1)), OwnedBytes::Unnamed);
}

#[test]
fn a_file_of_another_length_gives_unnamed_bytes() {
    let words = naming(HCCA);
    assert_eq!(owned(&words[..WORDS - 1]), OwnedBytes::Unnamed);
    let mut long = words.to_vec();
    long.push(RegisterWord::UNKNOWN);
    assert_eq!(owned(&long), OwnedBytes::Unnamed);
}

#[test]
fn recording_a_walk_keeps_the_owned_range_words() {
    let hcca = 0x1_0000_0000 | HCCA;
    let mut words = naming(hcca);
    let read = std::collections::BTreeSet::from([HCCA, HCCA + 0x200]);
    assert!(super::record::record_walk(&mut words, &read));
    assert_eq!(owned(&words), at(hcca + 0x80));
}
