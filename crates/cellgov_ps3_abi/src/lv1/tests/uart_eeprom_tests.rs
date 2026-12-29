//! The offsets of the served EEPROM bytes, held to the shell's uses of them.

use super::*;

#[test]
fn the_served_offsets_hold_the_shell_s_words_1_and_0_and_one_byte_with_a_second_effect() {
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
    // The getter's byte, the two words and the hddcopy byte, ascending.
    let listed: Vec<u32> = std::iter::once(0x48C0A)
        .chain(0x48C18..=0x48C1F)
        .chain([0x48C42])
        .collect();
    let served: Vec<u32> = EEPROM_BYTES.iter().map(|byte| byte.offset).collect();
    assert_eq!(served, listed);
}

#[test]
fn each_request_permits_the_offsets_of_lv1_s_list_and_each_served_byte() {
    // Both workers have this list [OFW-4.93 lv1 a:0x4F2C30-0x4F2D5C]
    // [OFW-4.93 lv1 a:0x4F5170-0x4F52B8].
    // Columns: the first offset, the last offset and whether lv1 permits the
    // offsets.
    let runs = [
        (0, 0x2EFF, false),
        (0x2F00, 0x30FF, true),
        (0x3100, 0x48BFF, false),
        (0x48C00, 0x48C00, true),
        (0x48C01, 0x48C01, false),
        (0x48C02, 0x48C02, true),
        (0x48C03, 0x48C05, false),
        (0x48C06, 0x48C07, true),
        (0x48C08, 0x48C09, false),
        (0x48C0A, 0x48C0A, true),
        (0x48C0B, 0x48C0B, false),
        (0x48C0C, 0x48C0D, true),
        (0x48C0E, 0x48C12, false),
        (0x48C13, 0x48C13, true),
        (0x48C14, 0x48C17, false),
        (0x48C18, 0x48C1F, true),
        (0x48C20, 0x48C2F, false),
        (0x48C30, 0x48C3C, true),
        (0x48C3D, 0x48C41, false),
        (0x48C42, 0x48C47, true),
        (0x48C48, 0x48C4F, false),
        (0x48C50, 0x48C61, true),
        (0x48C62, u32::MAX, false),
    ];
    assert!(runs.windows(2).all(|pair| pair[0].1 + 1 == pair[1].0));
    assert_eq!(GAME_OS_EEPROM_DISPATCHER_REQUESTS.len(), 2);
    let listed: Vec<_> = runs
        .iter()
        .filter(|run| run.2)
        .map(|run| run.0..=run.1)
        .collect();
    for row in GAME_OS_EEPROM_DISPATCHER_REQUESTS {
        // The ends of the runs do not show a range inside a refused run.
        assert_eq!(row.offsets, listed, "{:#x}", row.request);
        for (first, last, permitted) in runs {
            for offset in [first, last] {
                assert_eq!(row.permits_offset(offset), permitted, "{offset:#x}");
            }
        }
        for byte in EEPROM_BYTES {
            assert!(row.permits_offset(byte.offset), "{:#x}", byte.offset);
        }
    }
}
