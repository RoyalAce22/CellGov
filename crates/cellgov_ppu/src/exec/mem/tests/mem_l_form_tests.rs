//! The L forms of the AltiVec indexed loads and stores: each matches its base form.

use super::*;

/// The first byte and address of each `SharedWriteIntent` in `effects`, in order.
fn byte_writes(effects: &[Effect]) -> Vec<(u64, u8)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedWriteIntent { range, bytes, .. } => {
                Some((range.start().raw(), bytes.bytes()[0]))
            }
            _ => None,
        })
        .collect()
}

/// Runs `base` and `l_form` from the same `setup` and asserts that both
/// give the same verdict, architectural state and effects.
///
/// `setup` returns the state before the run and the bytes of one region at
/// address 0. The function returns the state and effects of the L form.
fn assert_l_form_matches(
    base: PpuInstruction,
    l_form: PpuInstruction,
    setup: impl Fn() -> (PpuState, Vec<u8>),
) -> (PpuState, Vec<Effect>) {
    let run = |insn: &PpuInstruction| {
        let (mut s, mem) = setup();
        let mut effects = Vec::new();
        let verdict = exec_with_mem(insn, &mut s, 0, &mem, &mut effects);
        (verdict, s, effects)
    };
    let (base_verdict, base_state, base_effects) = run(&base);
    let (l_verdict, l_state, l_effects) = run(&l_form);
    assert_eq!(
        l_verdict, base_verdict,
        "{l_form:?} verdict differs from {base:?}"
    );
    assert_eq!(
        l_state.observation_fields(),
        base_state.observation_fields(),
        "{l_form:?} state differs from {base:?}"
    );
    assert_eq!(
        l_effects, base_effects,
        "{l_form:?} effects differ from {base:?}"
    );
    (l_state, l_effects)
}

#[test]
fn lvxl_matches_lvx_semantics() {
    // lvxl is lvx with an ignored cache hint; same bytes -> same VR.
    let pattern: [u8; 16] = [
        0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E,
        0x2F,
    ];
    let (s, _) = assert_l_form_matches(
        PpuInstruction::Lvx {
            vt: 4,
            ra: 1,
            rb: 2,
        },
        PpuInstruction::Lvxl {
            vt: 4,
            ra: 1,
            rb: 2,
        },
        || {
            let mut mem = vec![0u8; 0x200];
            mem[0x100..0x110].copy_from_slice(&pattern);
            let mut s = PpuState::new();
            s.set_gpr(1, 0x100);
            s.set_gpr(2, 0);
            (s, mem)
        },
    );
    assert_eq!(s.vr[4], u128::from_be_bytes(pattern));
}

#[test]
fn lvlxl_matches_lvlx_semantics() {
    let pattern: [u8; 16] = [
        0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF,
        0x10,
    ];
    let (s, _) = assert_l_form_matches(
        PpuInstruction::Lvlx {
            vt: 5,
            ra: 1,
            rb: 2,
        },
        PpuInstruction::Lvlxl {
            vt: 5,
            ra: 1,
            rb: 2,
        },
        || {
            let mut mem = vec![0u8; 0x200];
            mem[0x100..0x110].copy_from_slice(&pattern);
            let mut s = PpuState::new();
            s.set_gpr(1, 0x100);
            s.set_gpr(2, 0x3);
            (s, mem)
        },
    );
    assert_eq!(s.vr[5], u128::from_be_bytes(pattern) << 24);
}

#[test]
fn stvlxl_matches_stvlx_semantics() {
    let (_, effects) = assert_l_form_matches(
        PpuInstruction::Stvlx {
            vs: 3,
            ra: 1,
            rb: 2,
        },
        PpuInstruction::Stvlxl {
            vs: 3,
            ra: 1,
            rb: 2,
        },
        || {
            let mut s = PpuState::new();
            s.set_gpr(1, 0x100);
            s.set_gpr(2, 0xC); // 16 - 12 = 4 bytes
            s.set_vr(
                3,
                u128::from_be_bytes([
                    0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xAB, 0xAC,
                    0xAD, 0xAE, 0xAF,
                ]),
            );
            (s, vec![0u8; 0x200])
        },
    );
    assert_eq!(
        byte_writes(&effects),
        vec![(0x10C, 0xA0), (0x10D, 0xA1), (0x10E, 0xA2), (0x10F, 0xA3)]
    );
}

#[test]
fn stvrxl_matches_stvrx_semantics() {
    let (_, effects) = assert_l_form_matches(
        PpuInstruction::Stvrx {
            vs: 3,
            ra: 1,
            rb: 2,
        },
        PpuInstruction::Stvrxl {
            vs: 3,
            ra: 1,
            rb: 2,
        },
        || {
            let mut s = PpuState::new();
            s.set_gpr(1, 0x100);
            s.set_gpr(2, 0x2); // 2 bytes from VS[14..16] -> [0x100, 0x101]
            s.set_vr(
                3,
                u128::from_be_bytes([
                    0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xBB, 0xBC,
                    0xBD, 0xBE, 0xBF,
                ]),
            );
            (s, vec![0u8; 0x200])
        },
    );
    assert_eq!(byte_writes(&effects), vec![(0x100, 0xBE), (0x101, 0xBF)]);
}
