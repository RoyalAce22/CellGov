//! The words of `SPU_Status` that a supervisor program loads while an SPU
//! runs, and after a stop with a code, a stop request, a halt and an invalid
//! instruction.

use cellgov_ps3_abi::hw::spu::{SPU_RD_IN_MBOX, SPU_STATUS_P, SPU_STATUS_W};

use super::run::{spu_rdch, IN_MBOX, NPC, RUN_CNTL, SPU_HALT, SPU_LOOP, START, STATUS};
use super::*;

/// `stop 0x3FFF` sets each bit of the stop code [SPU-ISA p:238 s:10].
const SPU_STOP_ALL_CODE_BITS: u32 = 0x3FFF;

/// The unassigned instruction word of the probe.
const SPU_INVALID: u32 = 0x9000_0000;

/// The `SPU_Status` words of one case of the captures.
struct Case {
    coded_stop: u64,
    /// The word while the SPU runs, for a case that the kernel stops.
    running: Option<u64>,
    second_stop: u64,
}

/// The words of a capture's frame.
fn frame_words(path: &std::path::Path) -> Vec<u64> {
    let payload = cellgov_micro_suite::frame_payload(path);
    let words = payload.as_chunks::<4>().0.iter();
    let words: Vec<u64> = words
        .map(|word| u64::from(u32::from_be_bytes(*word)))
        .collect();
    assert_eq!(words[..2], [0, 0], "the probe ran every step");
    words
}

/// The cases of a branch to itself, a wait, a halt and an invalid
/// instruction.
///
/// In `spu_raw_status_restart`, the console also ran the stop behind the
/// halt. So `spu_raw_status_halt`, which has `nop`s there, gives the halt.
fn console() -> [Case; 4] {
    let path = cellgov_micro_suite::required_capture!("spu_raw_status_restart", "cgov_frame.bin");
    let words = frame_words(&path);
    let case = |k: usize| {
        let record = &words[4 + 8 * k..][..8];
        assert_eq!(record[1], record[2], "case {k}: each sample is the same");
        Case {
            coded_stop: record[0],
            running: (record[3] != 0).then_some(record[1]),
            second_stop: record[4],
        }
    };
    let path = cellgov_micro_suite::required_capture!("spu_raw_status_halt", "cgov_frame.bin");
    let halt = frame_words(&path);
    let halt = Case {
        coded_stop: halt[4],
        running: None,
        second_stop: halt[5],
    };
    [case(0), case(1), halt, case(3)]
}

impl Program {
    /// Starts the SPU at `at` of its local store.
    fn start_spu_at(&mut self, at: u32) {
        self.push([li(10, at), stw(10, PROBLEM, NPC)]);
        self.push([li(10, 1), stw(10, PROBLEM, RUN_CNTL)]);
    }

    /// Loads `SPU_Status` until `bit` is 1.
    fn wait_for_status(&mut self, bit: u32) {
        let again = self.next();
        // lwz; andi. r8, r8, bit; beq again
        self.push([
            lwz(8, PROBLEM, STATUS),
            0x7000_0000 | (8 << 21) | (8 << 16) | bit,
        ]);
        let back = again.wrapping_sub(self.next()) as u32 & 0xFFFC;
        self.push([0x4182_0000 | back]);
    }
}

#[test]
fn the_status_after_a_stop_with_a_code_gives_no_code_in_the_next_run_as_on_the_console() {
    let status = lwz(8, PROBLEM, STATUS);
    let entries = [SPU_LOOP, spu_rdch(3, SPU_RD_IN_MBOX), SPU_HALT, SPU_INVALID];
    let cases = console();
    let mut program = Program::new();
    program.store_spu_code(&[&[SPU_STOP_ALL_CODE_BITS][..], &entries].concat());
    let mut expected = Vec::new();
    for (k, (at, case)) in (START + 4..).step_by(4).zip(&cases).enumerate() {
        program.start_spu_at(START);
        program.wait_for_stop();
        program.send_load(None, status);
        program.start_spu_at(at);
        expected.push(case.coded_stop);
        let mut second_stop = case.second_stop;
        if let Some(running) = case.running {
            let waits = k == 1;
            if waits {
                program.wait_for_status(SPU_STATUS_W);
                // [CBEA p:94 s:8.5.2] A stop request leaves W at 1 while the SPU waits. The console reads 0 there.
                second_stop |= u64::from(SPU_STATUS_W);
            }
            program.send_load(None, status);
            program.push([li(10, 0), stw(10, PROBLEM, RUN_CNTL)]);
            expected.push(running);
        }
        program.wait_for_stop();
        program.send_load(None, status);
        expected.push(second_stop);
    }
    let (words, _) = program.words();
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn the_kernels_wait_for_a_stop_code_bit_ends_at_the_stop_that_sets_it() {
    /// [OFW-4.93 lv2_kernel a:0x8000000000036204-0x8000000000036224]
    const CODE_WAIT: u64 = 0x8000_0000_0003_6204;
    const STOP_WITH_THE_BIT: u32 = 0x1234;
    let mut program = Program::new();
    program.start_spu(&[spu_rdch(3, SPU_RD_IN_MBOX), STOP_WITH_THE_BIT]);
    program.push([li(28, 0)]);
    let again = program.next();
    program.at_site(CODE_WAIT, lwz(8, PROBLEM, STATUS));
    program.push([
        // rlwinm r9, r8, 0, 3, 3; rlwinm r0, r8, 0, 30, 30
        0x5509_00C6,
        0x5500_07BC,
        // cmpwi cr6, r9, 0; cmpwi cr7, r0, 0
        0x2F09_0000,
        0x2F80_0000,
        // The SPU cannot stop before this message, so the first load has P = 0.
        li(10, 1),
        stw(10, PROBLEM, IN_MBOX),
        // addi r28, r28, 1
        0x3B9C_0001,
    ]);
    // beq cr7, again; beq cr6, again
    for branch in [0x419E_0000, 0x419A_0000] {
        let back = again.wrapping_sub(program.next()) as u32 & 0xFFFC;
        program.push([branch | back]);
    }
    program.push(send_r8());
    program.push([mr(8, 28)]);
    program.push(send_r8());
    let (words, _) = program.words();
    let stopped = u64::from(STOP_WITH_THE_BIT << 16 | SPU_STATUS_P);
    assert_eq!(words[0], stopped, "{words:x?}");
    assert!(words[1] > 1, "{words:x?}");
}
