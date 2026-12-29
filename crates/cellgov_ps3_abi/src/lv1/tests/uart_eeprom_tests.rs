//! The offsets of the served EEPROM bytes, held to the shell's uses of them.

use super::*;

#[test]
fn the_shell_s_words_start_as_1_and_0_and_only_the_hddcopy_byte_has_a_second_effect() {
    // The bytes are those of a private backup of the reference console.
    // Facts: `topic:lv1.uart.eeprom_bytes`.
    let word = |offset: u32| {
        u32::from_be_bytes(std::array::from_fn(|at| {
            let byte = eeprom_byte(offset + at as u32).expect("a served byte");
            byte.value
        }))
    };
    assert_eq!((word(0x48C18), word(0x48C1C)), (1, 0));
    // A write of 0x48C42 also writes a repository node
    // [OFW-4.93 lv1 a:0x4F552C-0x4F5548].
    let second: Vec<u32> = EEPROM_BYTES
        .iter()
        .filter(|byte| !byte.plain_write)
        .map(|byte| byte.offset)
        .collect();
    assert_eq!(second, [0x48C42]);
    assert!(EEPROM_BYTES.is_sorted_by_key(|byte| byte.offset));
}
