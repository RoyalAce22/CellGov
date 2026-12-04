//! `bgx` with RA equal to RB and the reserved bits of the RT borrow input
//! set, held to the `spu_bgx_reserved_bits` probe's committed capture.
//! With RA equal to RB the borrow decides the result, so each word shows
//! which RT bits the console reads as the borrow.

use crate::support::{assert_cases, assert_console_stop, console_end, run_probe_program};

/// The probe whose console capture this file replays.
const PROBE: &str = "spu_bgx_reserved_bits";

/// `tests/micro/spu/spu_bgx_reserved_bits/spu/main.S` as the SPU assembler
/// encodes it (`spu-objdump` of the built image), from address 0: case
/// `k` loads RT, RA and RB from input set `k`, runs `bgx $3, $4, $5` and
/// stores `$3`.
const PROGRAM: [u32; 21] = [
    0x3382_0003,
    0x3382_0184,
    0x3382_0305,
    0x6861_4203,
    0x2382_7e03,
    0x3382_0383,
    0x3382_0504,
    0x3382_0685,
    0x6861_4203,
    0x2382_7d83,
    0x3382_0703,
    0x3382_0884,
    0x3382_0a05,
    0x6861_4203,
    0x2382_7d03,
    0x3382_0a83,
    0x3382_0c04,
    0x3382_0d85,
    0x6861_4203,
    0x2382_7c83,
    0x0000_2000,
];

/// The input sets at 0x1000, as (RT, RA, RB) quadwords, RA equal to RB.
const INPUTS: [[[u32; 4]; 3]; 4] = [
    [
        [0xFFFF_FFFE, 0xFFFF_FFFF, 0x0000_0002, 0x8000_0001],
        [5; 4],
        [5; 4],
    ],
    [
        [0xFFFF_FFFE, 0xFFFF_FFFF, 0x0000_0002, 0x8000_0001],
        [0; 4],
        [0; 4],
    ],
    [
        [0x7FFF_FFFE, 0x7FFF_FFFF, 0xAAAA_AAAA, 0x5555_5555],
        [0xFFFF_FFFF; 4],
        [0xFFFF_FFFF; 4],
    ],
    [
        [0x0000_0000, 0x0000_0001, 0xFFFF_FFFE, 0x0000_0003],
        [0x8000_0000; 4],
        [0x8000_0000; 4],
    ],
];
const CASES: usize = 4;

#[test]
fn bgx_with_equal_operands_ends_each_reserved_bit_case_as_on_the_console() {
    let Some(console) = console_end(PROBE, CASES * 4) else {
        return;
    };
    assert_console_stop(&console);

    let (stop, cellgov) = run_probe_program(&PROGRAM, &INPUTS, CASES * 4);
    assert_eq!(stop, (console.status, console.npc));
    assert_cases(&cellgov, &console.results, |k| {
        format!(
            "case {k}: bgx on input set {k} (RT, RA, RB) {:08x?}",
            INPUTS[k]
        )
    });
}
