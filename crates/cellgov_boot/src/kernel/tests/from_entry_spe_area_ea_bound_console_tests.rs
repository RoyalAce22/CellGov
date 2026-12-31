//! An atomic command of an SPU behind an area, at the addresses above 4 GB
//! of the `spu_ea_bound` console capture. One of them is above 42 bits, the
//! size of a real address.
//!
//! On the console, `MFC_DAR` names the whole address and the cause is a
//! data-segment fault. The program of this test has no segment there either.

use cellgov_ps3_abi::lv2::spu::event;

use super::*;

/// The cases of the probe that run a getllar, one for each high word.
const GETLLAR_CASES: std::ops::Range<usize> = 4..8;

/// The cause and `MFC_DAR` of the event of `case`.
fn console_fault(payload: &[u8], case: usize) -> (u32, u64) {
    let word = |at: usize| u32::from_be_bytes(payload[at..][..4].try_into().unwrap());
    let at = 16 + 48 * case;
    let dar = u64::from(word(at + 16)) << 32 | u64::from(word(at + 20));
    (word(at + 12), dar)
}

#[test]
fn an_atomic_command_with_no_segment_faults_at_its_whole_address_as_on_the_console() {
    let path = cellgov_micro_suite::required_capture!("spu_ea_bound", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let faults = GETLLAR_CASES.map(|case| console_fault(&payload, case));
    let mut above_a_real_address = 0;
    for (cause, ea) in faults {
        assert_eq!(cause, event::EXCEPTION_MFC_SEGMENT, "{ea:#x}");
        above_a_real_address += u32::from(ea >> 42 != 0);
        // The capture holds only the getllar.
        // [CBEA p:120 s:9.1.7] The address of each MFC command is translated, and a segment fault raises the MFC data-segment interrupt.
        for word in [MFC_GETLLAR, MFC_PUTLLUC, MFC_PUTQLLUC] {
            let [high, low] = spu_word(3, (ea >> 32) as u32);
            let mut code = vec![high, low, spu_wrch(MFC_EAH, 3)];
            code.extend(command(word, LINE, ea as u32, 128, 0));
            let mut program = with_spu(&[], &code);
            program.wait_for_stop();
            let pc = u64::from(START) + 4 * (code.len() as u64 - 1);
            let segment = MfcRefusal::Translation(MfcTranslationError::Segment { ea });
            let expected = refused(pc, word, ea, segment);
            assert_eq!(program.run().stop, expected, "{word:#x} {ea:#x}");
        }
    }
    assert_eq!(above_a_real_address, 1);
}
