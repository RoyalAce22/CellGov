use super::*;

fn word(data: &[u8; IDENTIFICATION_BYTES], word: usize) -> u16 {
    u16::from_le_bytes([data[2 * word], data[2 * word + 1]])
}

/// The answer of the 4.93 kernel's own question whether the disk with the
/// identification `data` has sectors of 4096 bytes, or `None` when the
/// kernel takes `data` for an error
/// [OFW-4.93 lv2_kernel a:0x80000000002A6C00-0x80000000002A6CD0]
/// [OFW-4.93 lv2_kernel a:0x80000000002A6D68-0x80000000002A6DBC].
fn kernel_forces_4096(data: &[u8; IDENTIFICATION_BYTES]) -> Option<bool> {
    if word(data, 0) & 0x8004 != 0 {
        return None;
    }
    let sizes = word(data, 106);
    let logical = u32::from(word(data, 117)) | u32::from(word(data, 118)) << 16;
    let in_4096 = |value: u32| value != 0 && value & 0xFFF == 0;
    Some(match sizes & 0xF000 {
        0x6000 => sizes & 0xF == 3,
        0x5000 => in_4096(logical),
        0x7000 => logical != 0 && logical & 0xFF == 0 && (logical << (sizes & 0xF)) & 0xFFF == 0,
        _ => false,
    })
}

#[test]
fn the_kernel_takes_512_byte_sectors_for_the_declared_disk() {
    let mut data = declared_identification(0x0DF9_4BB0);
    assert_eq!(kernel_forces_4096(&data), Some(false));
    // Eight logical sectors in a physical one.
    data[212..214].copy_from_slice(&[0x03, 0x60]);
    assert_eq!(kernel_forces_4096(&data), Some(true));
}

#[test]
fn the_declared_identification_holds_the_size_the_features_and_the_made_up_names() {
    // The word numbers are those of Linux `include/linux/ata.h`, `ATA_ID_*`.
    let data = declared_identification(0x0001_2345_6789);
    let words = |first: usize, count: usize| -> Vec<u16> {
        (first..first + count).map(|at| word(&data, at)).collect()
    };
    assert_eq!(words(100, 4), [0x6789, 0x2345, 0x0001, 0]);
    assert_eq!(words(60, 2), [0xFFFF, 0x0FFF]);
    let small = declared_identification(0x0DF9_4BB0);
    assert_eq!([word(&small, 60), word(&small, 61)], [0x4BB0, 0x0DF9]);
    // The kernel swaps the bytes of each word of a name
    // [OFW-4.93 lv2_kernel a:0x80000000002A2CDC-0x80000000002A2D18].
    let name = |first: usize, count: usize| -> Vec<u8> {
        words(first, count)
            .iter()
            .flat_map(|w| w.to_be_bytes())
            .collect()
    };
    assert_eq!(name(10, 10), *b"CELLGOV             ");
    assert_eq!(name(27, 20), *b"CellGov declared disk                   ");
    assert_eq!(
        [49, 83, 86, 106].map(|at| word(&data, at)),
        [0x0300, 0x4400, 0x0400, 0x4000]
    );
    let set: Vec<usize> = (0..IDENTIFICATION_BYTES / 2)
        .filter(|&at| word(&data, at) != 0)
        .collect();
    let named: Vec<usize> = (10..20)
        .chain(27..47)
        .chain([49, 60, 61, 83, 86, 100, 101, 102, 106])
        .collect();
    assert_eq!(set, named);
}

#[test]
fn the_block_of_the_kernels_question_reads_the_identification() {
    // [OFW-4.93 lv2_kernel a:0x80000000002A6B94-0x80000000002A6BE8]
    let mut block = [0; ATA_BLOCK_BYTES];
    block[11] = 0xEC;
    block[19] = 1;
    block[23] = 1;
    block[26] = 2;
    let read = AtaBlock::read(&block);
    let expected = AtaBlock {
        command: 0xEC,
        protocol: 1,
        direction: 1,
        transfer_bytes: 512,
    };
    assert_eq!(read, expected);
    assert!(read.reads_identification());
    for other in [
        AtaBlock {
            protocol: 3,
            ..read
        },
        AtaBlock {
            direction: 0,
            ..read
        },
        AtaBlock {
            transfer_bytes: 1024,
            ..read
        },
    ] {
        assert!(!other.reads_identification(), "{other:?}");
    }
}
