use serde_json::json;

use super::set_tests::{load, rdch, replay_one, vector, wrch, STOP};
use super::SpuReferenceEnd;

use cellgov_ps3_abi::hw::spu::{
    event, MFC_ATOMIC_STAT_G, MFC_ATOMIC_STAT_S, MFC_CMD, MFC_EAH, MFC_EAL, MFC_GETLLAR, MFC_LSA,
    MFC_PUT, MFC_PUTLLC, MFC_RD_ATOMIC_STAT, MFC_SIZE, MFC_TAG_ID,
};

/// The reserved lock line in main storage.
const LINE: u32 = 0x4000;
/// The local-store buffer the getllar fills and the putllc stores from.
const LINE_BUFFER: u32 = 0x2000;
/// The local-store source of the plain put.
const PUT_BUFFER: u32 = 0x3000;

/// The words that issue one MFC command with tag 0.
fn command(opcode: u32, lsa: u32, ea: u32, size: u32) -> Vec<u32> {
    let mut words = Vec::new();
    for (channel, value) in [
        (MFC_LSA, lsa),
        (MFC_EAH, 0),
        (MFC_EAL, ea),
        (MFC_SIZE, size),
        (MFC_TAG_ID, 0),
        (MFC_CMD, opcode),
    ] {
        words.extend(load(1, value));
        words.push(wrch(channel, 1));
    }
    words
}

/// Replays getllar of the line, then `between`, then putllc of the line.
/// Returns the getllar status word, the putllc status word and the
/// pending lock-line reservation lost event bit.
fn reserve_then_store(between: &[u32]) -> (u32, u32, u32) {
    let mut words = command(MFC_GETLLAR, LINE_BUFFER, LINE, 128);
    words.push(rdch(3, MFC_RD_ATOMIC_STAT));
    words.extend_from_slice(between);
    words.extend(command(MFC_PUTLLC, LINE_BUFFER, LINE, 128));
    words.push(rdch(5, MFC_RD_ATOMIC_STAT));
    words.push(STOP);
    let mut vector = vector(&words);
    vector["world"] = json!({"memory": [{"at": LINE, "hex": "00".repeat(128)}]});
    // The program is 57 words at most; the bound leaves room past the stop.
    vector["step_limit"] = json!(256);
    let replay = replay_one(vector);
    // The run reaches the stop, so the putllc status read ran and no
    // store was refused.
    assert_eq!(replay.end, SpuReferenceEnd::Stopped);
    let word = |reg: usize| {
        let bytes = &replay.snapshot.state.regs[reg];
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    };
    let lost = replay.snapshot.state.channels.pending_events & event::LR;
    (word(3), word(5), lost)
}

#[test]
fn a_putllc_with_no_put_between_keeps_the_reservation() {
    // [CBEA p:131 s:9.4] a putllc that kept its reservation reads 0.
    // The spu_own_put_reservation console capture, case 0: no lost event.
    assert_eq!(reserve_then_store(&[]), (MFC_ATOMIC_STAT_G, 0, 0));
}

#[test]
fn an_own_put_to_the_reserved_line_makes_the_putllc_fail() {
    // The spu_own_put_reservation console capture, case 1: the SPU's own
    // put over its reserved line clears the reservation, raises the lost
    // event, and the putllc status reads S.
    let put = command(MFC_PUT, PUT_BUFFER, LINE, 16);
    assert_eq!(
        reserve_then_store(&put),
        (MFC_ATOMIC_STAT_G, MFC_ATOMIC_STAT_S, event::LR)
    );
}
