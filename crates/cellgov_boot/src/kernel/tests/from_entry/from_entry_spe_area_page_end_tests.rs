//! The commands of an SPU program whose main storage reaches the end of a
//! page, with pages that are next to each other only in the segment.

use super::super::proxy::{LOADED, SAVED};
use super::super::translation::READ_WRITE;
use super::*;

#[path = "from_entry_spe_area_page_end_console_tests.rs"]
mod console;

/// The local store address of the bytes that the commands move.
const BUFFER: u32 = 0x1000;

/// A page that no entry maps, after the last page of [`SAVED`].
const UNMAPPED: u32 = SAVED[2].0 + 1;

/// The effective address of byte `offset` of the page `page`.
fn address(page: u32, offset: u32) -> u32 {
    SEGMENT | ((page << 12) + offset)
}

fn read(rt: &Runtime, real: u32, len: u32) -> Vec<u8> {
    let range = ByteRange::new(GuestAddr::new(u64::from(real)), u64::from(len)).unwrap();
    rt.memory().read(range).unwrap().to_vec()
}

/// The command `word` for `size` bytes at the local store address
/// [`BUFFER`] and at the effective address `ea`, and the wait for it. A
/// `list` form moves them as two elements of the same size.
fn transfer(word: u32, ea: u32, size: u32) -> Vec<u32> {
    let mut code = match word {
        MFC_GETL | MFC_PUTL => {
            let half = size / 2;
            let mut code = list([(half, ea), (half, ea + half)]);
            code.extend(command(word, BUFFER, LIST, 16, 0));
            code
        }
        _ => command(word, BUFFER, ea, size, 0),
    };
    code.extend(wait());
    code
}

#[test]
fn a_command_of_the_spu_moves_its_bytes_over_each_page_that_it_reaches() {
    // The commands, the pages of the source and of the destination, the
    // offset of the first byte in its page, and the size. The bytes of the
    // third and the fourth row end exactly at the end of a page. The source
    // of the third row and the destination of the fourth one end there in
    // front of a page that no entry maps.
    let rows = [
        (MFC_GET, MFC_PUT, &LOADED[..], &SAVED[..], 0x800, 0x2000),
        (MFC_GETL, MFC_PUTL, &LOADED, &SAVED, 0x800, 0x2000),
        (MFC_GET, MFC_PUT, &SAVED[1..], &LOADED[..2], 0x800, 0x1800),
        (MFC_GETL, MFC_PUTL, &LOADED, &SAVED[1..], 0x800, 0x1800),
        (MFC_GET, MFC_PUT, &LOADED, &SAVED, 0xF80, 0x100),
        (MFC_GET, MFC_PUT, &LOADED, &SAVED, 0xFF0, 0x20),
    ];
    for (load, store, from, to, first, size) in rows {
        let mut program = Program::with_source();
        for (page, real) in LOADED.into_iter().chain(SAVED) {
            program.map_page(page, real | READ_WRITE);
        }
        // A doubleword at each side of each page end, and at both ends of
        // the source.
        let mut words = vec![0, size - 8];
        for end in [0x1000, 0x2000].map(|end| end - first) {
            words.extend([end - 8, end].into_iter().filter(|&at| at < size));
        }
        for &offset in &words {
            let at = first + offset;
            program.set_address(9, from[0].0 + (at >> 12), at & 0xFFF);
            program.push([li(10, 0x100 + (offset >> 3)), std(10, 9, 0)]);
        }
        let mut code = transfer(load, address(from[0].0, first), size);
        code.extend(transfer(store, address(to[0].0, first), size));
        code.push(SPU_STOP);
        program.start_spu(&code);
        program.wait_for_stop();
        program.push(hypercall(STOP_CALL));
        let rt = program.stopped_runtime();

        let mut expected = vec![0; to.len() << 12];
        for offset in words {
            let at = (first + offset) as usize;
            let word = u64::from(0x100 + (offset >> 3));
            expected[at..at + 8].copy_from_slice(&word.to_be_bytes());
        }
        let pages = to.iter().map(|&(_, real)| read(&rt, real, 0x1000));
        let case = format!("{load:#x} {store:#x} {first:#x}+{size:#x}");
        let moved = pages.collect::<Vec<_>>().concat();
        let wrong = (0..expected.len()).find(|&at| moved[at] != expected[at]);
        assert_eq!(wrong, None, "{case}: the first wrong byte");
        for (n, &(page, _)) in (0..).step_by(0x1000).zip(to) {
            let put = MfcAccess::Put;
            let ea = u64::from(address(page, 0));
            let entry = rt.translate_spu_mfc_address(u64::from(SPU), ea, put);
            let reached = n < first + size;
            let writes = entry.unwrap().entry_writes;
            assert_eq!(writes.is_empty(), reached, "{case}: page {page:#x}");
        }
    }
}

#[test]
fn an_sdcrz_clears_its_blocks_in_each_page_and_no_byte_after_them() {
    let mut program = Program::with_source();
    for (page, real) in LOADED {
        program.map_page(page, real | READ_WRITE);
        for offset in [0, 0x800, 0xFF8] {
            program.set_address(9, page, offset);
            program.push([li(10, 0x77), std(10, 9, 0)]);
        }
    }
    let mut code = command(MFC_SDCRZ, 0, address(LOADED[0].0, 0x800), 0x1000, 0);
    code.extend(wait());
    code.push(SPU_STOP);
    program.start_spu(&code);
    program.wait_for_stop();
    program.push(hypercall(STOP_CALL));
    let rt = program.stopped_runtime();
    let held = LOADED.map(|(_, real)| {
        [0, 0x800, 0xFF8].map(|offset| read(&rt, real + offset, 8) == 0x77u64.to_be_bytes())
    });
    let expected = [[true, false, false], [false, true, true], [true; 3]];
    assert_eq!(held, expected);
}

#[test]
fn a_command_whose_second_page_refuses_it_stops_by_name_and_moves_no_byte() {
    use MfcTranslationError::{NotFound, Protection};
    const FIRST_PAGE: (u32, u32) = LOADED[0];
    const READ_ONLY_PAGE: (u32, u32) = LOADED[1];
    let read_only = u64::from(address(READ_ONLY_PAGE.0, 0));
    let hole = u64::from(address(UNMAPPED, 0));
    let last = SAVED[2];
    let rows = [
        (MFC_GET, last, NotFound { ea: hole }),
        (MFC_PUT, last, NotFound { ea: hole }),
        (MFC_SDCRZ, last, NotFound { ea: hole }),
        (MFC_PUT, FIRST_PAGE, Protection { ea: read_only }),
        (MFC_SDCRZ, FIRST_PAGE, Protection { ea: read_only }),
    ];
    for (word, (page, real), error) in rows {
        let mut program = Program::with_source();
        program.map_page(FIRST_PAGE.0, FIRST_PAGE.1 | READ_WRITE);
        program.map_page(READ_ONLY_PAGE.0, READ_ONLY_PAGE.1 | MEMORY_READ_ONLY);
        program.map_page(last.0, last.1 | READ_WRITE);
        program.set_address(9, page, 0xF80);
        program.push([li(10, 0x77), std(10, 9, 0)]);
        // The get fills the local store at [`BUFFER`]. A refused put would
        // read it, and a refused get would write it.
        let mut code = transfer(MFC_GET, SOURCE, 0x100);
        let ea = address(page, 0xF80);
        code.extend(command(word, BUFFER, ea, 0x100, 0));
        program.start_spu(&code);
        program.wait_for_stop();
        let pc = u64::from(START) + 4 * (code.len() as u64 - 1);
        let expected = refused(pc, word, ea, MfcRefusal::Translation(error));

        let (mut rt, threads) = program.start();
        let run = run_started_kernel(&mut rt, "4.93", threads);
        assert_eq!(run.stop, expected, "{word:#x}: {error}");
        let front = read(&rt, real + 0xF80, 8);
        assert_eq!(front, 0x77u64.to_be_bytes(), "{word:#x}: {error}");
        let moved = |bytes: &Vec<u8>| bytes[..] == u64::from(FIRST).to_be_bytes();
        let held = (0..16)
            .filter_map(|id| rt.registry().get(cellgov_event::UnitId::new(id)))
            .filter_map(|unit| unit.read_local_store(BUFFER, 8).ok());
        assert_eq!(held.filter(moved).count(), 1, "{word:#x}: {error}");
    }
}
