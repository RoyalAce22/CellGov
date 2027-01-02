//! The commands of the `spu_mfc_put_crosses_rodata` console capture, which an
//! SPU behind an area issues here. They start in the last line of a writable
//! page, and two of them end in the read-only page after it.
//!
//! The two pages are not next to each other in real memory here. On the
//! console, the refused put lands its first line. CellGov stops the run at
//! that put and lands no byte of it.

use cellgov_ps3_abi::lv2::spu::event;

use super::*;

const WRITABLE: (u32, u32) = LOADED[0];
const READ_ONLY: (u32, u32) = LOADED[1];

/// The offset in [`WRITABLE`] of the first byte of each command.
const LAST_LINE: u32 = 0x1000 - 128;

/// The word that the probe's puts write.
const FILL: u32 = 0xA5A5_A5A5;

/// What the SPU of the probe reports after a command that completes.
const EXIT_DONE: u32 = 0x600D;

/// The offsets, in the last line, of the words that the capture holds, with
/// the words that the probe writes there first.
const WATCHED: [(u32, u32); 2] = [(0, 0x7A11_0000), (124, 0x7A11_001F)];

#[test]
fn a_command_over_the_end_of_a_page_moves_the_bytes_that_the_console_moves_or_stops_by_name() {
    let path =
        cellgov_micro_suite::required_capture!("spu_mfc_put_crosses_rodata", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(payload[at..][..4].try_into().unwrap());
    let console_page = word(12);

    let ea = address(WRITABLE.0, LAST_LINE);
    let rows = [(MFC_PUT, 128), (MFC_PUT, 256), (MFC_GET, 256)];
    assert_eq!(word(8) as usize, rows.len());
    for (case, (command_word, size)) in rows.into_iter().enumerate() {
        let at = 16 + 80 * case;
        assert_eq!(word(at + 68), console_page - 128, "case {case}");
        let console_main = [word(at + 60), word(at + 72)];

        let mut program = Program::with_source();
        program.map_page(WRITABLE.0, WRITABLE.1 | READ_WRITE);
        program.map_page(READ_ONLY.0, READ_ONLY.1 | MEMORY_READ_ONLY);
        program.set_address(9, WRITABLE.0, LAST_LINE);
        for (offset, value) in WATCHED {
            program.push([lis(10, value >> 16), ori(10, 10, value & 0xFFFF)]);
            program.push([stw(10, 9, offset)]);
        }
        let mut code = Vec::new();
        if command_word == MFC_PUT {
            code.extend(spu_word(5, FILL));
            code.extend((0..size).step_by(16).map(|at| spu_stqa(5, BUFFER + at)));
        }
        code.extend(command(command_word, BUFFER, ea, size, 0));
        let pc = u64::from(START) + 4 * (code.len() as u64 - 1);
        code.extend(wait());
        code.push(SPU_STOP);
        program.start_spu(&code);
        program.wait_for_stop();
        program.push(hypercall(STOP_CALL));
        let main = |rt: &Runtime| {
            WATCHED.map(|(offset, _)| {
                let bytes = read(rt, WRITABLE.1 + LAST_LINE + offset, 4);
                u32::from_be_bytes(bytes.try_into().unwrap())
            })
        };

        if word(at + 48) == EXIT_DONE {
            let rt = program.stopped_runtime();
            assert_eq!(main(&rt), console_main, "case {case}: main storage");
            let first = word(at + 56).to_be_bytes();
            let stores = (0..16)
                .filter_map(|id| rt.registry().get(cellgov_event::UnitId::new(id)))
                .filter_map(|unit| unit.read_local_store(BUFFER, 4).ok());
            let held = stores.filter(|bytes| bytes[..] == first).count();
            assert_eq!(held, 1, "case {case}: the local store");
        } else {
            assert_eq!(case, 1, "only the put into the read-only page faults");
            assert_eq!(word(at + 12), event::EXCEPTION_MFC_STORAGE);
            let dar = u64::from(word(at + 16)) << 32 | u64::from(word(at + 20));
            let fault = u64::from(ea) + (dar - u64::from(word(at + 68)));
            let error = MfcTranslationError::Protection { ea: fault };
            let expected = refused(pc, command_word, ea, MfcRefusal::Translation(error));
            let (mut rt, threads) = program.start();
            let run = run_started_kernel(&mut rt, "4.93", threads);
            assert_eq!(run.stop, expected);
            assert_eq!(console_main, [FILL; 2], "the console lands the first line");
            assert_eq!(
                main(&rt),
                WATCHED.map(|(_, before)| before),
                "CellGov lands bytes of the put now: assert the console's words"
            );
        }
    }
}
