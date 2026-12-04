use super::*;

const VADDR: u64 = 0x1_0000;
const FILE_OFFSET: u64 = 0x10;
const FILESZ: u64 = 0x100;

fn segment() -> LoadSegment {
    LoadSegment {
        index: 0,
        file_offset: FILE_OFFSET,
        vaddr: VADDR,
        filesz: FILESZ,
        memsz: FILESZ,
        executable: true,
        writable: false,
        readable: true,
    }
}

/// A file that holds every byte the segment claims, each byte its own
/// file offset.
fn whole_file() -> Vec<u8> {
    (0..FILE_OFFSET + FILESZ)
        .map(|offset| offset as u8)
        .collect()
}

#[test]
fn the_readers_read_the_bytes_a_whole_file_holds() {
    let elf = whole_file();
    let segments = [segment()];
    let words = words_at(&elf, &segments, VADDR, 4).expect("four words");
    assert_eq!(words, [0x1011_1213, 0x1415_1617, 0x1819_1A1B, 0x1C1D_1E1F]);
    assert_eq!(
        read_u64_at(&elf, &segments, VADDR + 8),
        Some(0x1819_1A1B_1C1D_1E1F)
    );
    assert_eq!(read_i32_at(&elf, &segments, VADDR), Some(0x1011_1213));
}

#[test]
fn the_readers_refuse_a_segment_that_runs_past_the_file_end() {
    let mut elf = whole_file();
    elf.truncate(FILE_OFFSET as usize + 8);
    let segments = [segment()];
    assert_eq!(words_at(&elf, &segments, VADDR, 4), None);
    assert_eq!(read_u64_at(&elf, &segments, VADDR + 8), None);
    assert_eq!(read_i32_at(&elf, &segments, VADDR + 8), None);
}

#[test]
fn the_readers_read_the_last_bytes_of_a_file_that_ends_with_the_segment() {
    let elf = whole_file();
    let segments = [segment()];
    let end = VADDR + FILESZ;
    assert_eq!(
        read_u64_at(&elf, &segments, end - 8),
        Some(0x0809_0A0B_0C0D_0E0F)
    );
    assert_eq!(read_i32_at(&elf, &segments, end - 4), Some(0x0C0D_0E0F));
    assert_eq!(
        words_at(&elf, &segments, end - 4, 4),
        Some(vec![0x0C0D_0E0F])
    );
}

#[test]
fn the_readers_refuse_a_file_one_byte_short_of_the_segment_end() {
    let mut elf = whole_file();
    elf.truncate(elf.len() - 1);
    let segments = [segment()];
    let end = VADDR + FILESZ;
    assert_eq!(read_u64_at(&elf, &segments, end - 8), None);
    assert_eq!(read_i32_at(&elf, &segments, end - 4), None);
    assert_eq!(words_at(&elf, &segments, end - 4, 4), None);
    assert_eq!(
        read_u64_at(&elf, &segments, end - 16),
        Some(0x0001_0203_0405_0607)
    );
}
