use super::{frame_pairs, PAIR, READS};

fn whole() -> usize {
    READS * PAIR
}

/// The big-endian bytes of 0x0102030405060708, the first pair's address.
const ADDRESS_BYTES: &[u8] = b"\x01\x02\x03\x04\x05\x06\x07\x08";

/// The big-endian bytes of 0x1112131415161718, the first pair's
/// doubleword.
const VALUE_BYTES: &[u8] = b"\x11\x12\x13\x14\x15\x16\x17\x18";

#[test]
fn a_payload_of_the_expected_whole_pairs_parses_each_as_a_big_endian_address_then_doubleword() {
    let mut payload = vec![0; whole()];
    payload[..8].copy_from_slice(ADDRESS_BYTES);
    payload[8..PAIR].copy_from_slice(VALUE_BYTES);
    let pairs = frame_pairs("f", &payload, READS);
    assert_eq!(pairs.len(), READS);
    assert_eq!(pairs[0], (0x0102_0304_0506_0708, 0x1112_1314_1516_1718));
    assert_eq!(pairs[1], (0, 0));
}

#[test]
#[should_panic(expected = "f: 27 whole (address, doubleword) pairs")]
fn a_payload_with_a_trailing_partial_pair_is_refused() {
    frame_pairs("f", &vec![0; whole() + 5], READS);
}
