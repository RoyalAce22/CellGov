use super::hypercall_ctr_decrement_tests::{window, SC, VECTOR};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, pointers, word, Segment};
use super::hypercall_jump_table_alias_tests::{window as table_window, END};
use super::hypercall_tests::{li, KERNEL};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;

/// The routine that builds the constant, which a code pointer names.
pub(super) const BUILDER: u64 = KERNEL + 0x6000;

/// A routine that the builder calls.
pub(super) const ROUTINE: u64 = KERNEL + 0x7000;

/// One case: the words of the builder, the words of the routine, and
/// whether the constant escapes.
pub(super) type EscapeRow = (&'static str, Vec<u32>, Vec<u32>, bool);

/// `lis rt,0; ori rt,rt,value`.
pub(super) fn build(rt: u8, value: u16) -> [u32; 2] {
    [
        word(PpuInstruction::Addis { rt, ra: 0, imm: 0 }),
        word(PpuInstruction::Ori {
            ra: rt,
            rs: rt,
            imm: value,
        }),
    ]
}

/// [`build`] of `value` into `rt`, then `tail`.
pub(super) fn built(rt: u8, value: u16, tail: &[u32]) -> Vec<u32> {
    [build(rt, value).as_slice(), tail].concat()
}

/// `bl` from the builder word `index` to [`ROUTINE`].
pub(super) fn call_routine(index: u64) -> u32 {
    let from = BUILDER + 4 * index;
    let offset = i32::try_from(ROUTINE.wrapping_sub(from).cast_signed()).expect("in reach");
    word(PpuInstruction::B {
        offset,
        aa: false,
        link: true,
    })
}

/// `ld r3,0(r4); mtctr r3; bctr` at [`VECTOR`]: a real-mode branch to an
/// address that the code loads from storage.
fn loaded_bctr() -> Segment {
    code(
        VECTOR,
        &[
            word(PpuInstruction::Ld {
                rt: 3,
                ra: 4,
                imm: 0,
            }),
            word(PpuInstruction::Mtctr { rs: 3 }),
            word(PpuInstruction::Bcctr {
                bo: 0b10100,
                bi: 0,
                link: false,
            }),
        ],
    )
}

fn std_r1(rs: u8) -> u32 {
    word(PpuInstruction::Std { rs, ra: 1, imm: 0 })
}

fn cmpd(ra: u8, rb: u8) -> u32 {
    word(PpuInstruction::Cmpd { bf: 7, ra, rb })
}

fn addi(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra, imm })
}

/// The cases of [`a_constant_names_its_real_address_only_when_it_can_escape`],
/// sorted by name.
fn real_alias_rows() -> Vec<EscapeRow> {
    let blr = PPC_BLR;
    let kill = |rt: u8| li(rt, 0);
    vec![
        (
            "a branch to an address that no segment holds",
            built(
                9,
                0x3005,
                &[
                    word(PpuInstruction::B {
                        offset: 0x6010,
                        aa: true,
                        link: false,
                    }),
                    cmpd(3, 9),
                    kill(9),
                    blr,
                ],
            ),
            vec![],
            true,
        ),
        (
            "a call whose routine calls itself past the call depth",
            built(0, 0x3005, &[call_routine(2), kill(0), blr]),
            vec![
                word(PpuInstruction::B {
                    offset: 0,
                    aa: false,
                    link: true,
                }),
                blr,
            ],
            true,
        ),
        (
            "a call whose routine returns with the GPR",
            built(0, 0x3005, &[call_routine(2), kill(0), blr]),
            vec![cmpd(3, 0), blr],
            false,
        ),
        (
            "a call whose routine stores the GPR",
            built(0, 0x3005, &[call_routine(2), kill(0), blr]),
            vec![std_r1(0), blr],
            true,
        ),
        (
            "a call whose routine stores the GPR past a conditional return",
            built(0, 0x3005, &[call_routine(2), kill(0), blr]),
            vec![
                word(PpuInstruction::Bclr {
                    bo: 0b01100,
                    bi: 2,
                    link: false,
                }),
                std_r1(0),
                blr,
            ],
            true,
        ),
        (
            "a call whose routine writes LR before it returns",
            built(9, 0x3005, &[call_routine(2), kill(9), blr]),
            vec![word(PpuInstruction::Mtlr { rs: 3 }), blr],
            true,
        ),
        (
            "a call whose routine writes the GPR first",
            built(0, 0x3005, &[call_routine(2), kill(0), blr]),
            vec![
                word(PpuInstruction::Mflr { rt: 0 }),
                word(PpuInstruction::Mtlr { rs: 0 }),
                blr,
            ],
            false,
        ),
        (
            "a compare",
            built(9, 0x3005, &[cmpd(3, 9), kill(9), blr]),
            vec![],
            false,
        ),
        (
            "a popcntb into the GPR before a return",
            built(
                9,
                0x3005,
                &[word(PpuInstruction::Popcntb { ra: 9, rs: 3 }), blr],
            ),
            vec![],
            true,
        ),
        ("a return", built(9, 0x3005, &[blr]), vec![], true),
        (
            "a step into another GPR that only a compare reads",
            built(
                9,
                0x3005,
                &[addi(10, 9, 0x100), cmpd(3, 10), kill(9), kill(10), blr],
            ),
            vec![],
            false,
        ),
        (
            "a store",
            built(9, 0x3005, &[std_r1(9), kill(9), blr]),
            vec![],
            true,
        ),
        (
            "a store of a step into another GPR",
            built(
                9,
                0x3005,
                &[addi(10, 9, 0x100), kill(9), std_r1(10), kill(10), blr],
            ),
            vec![],
            true,
        ),
        (
            "a store past a taken branch",
            built(
                9,
                0x3005,
                &[
                    word(PpuInstruction::Bc {
                        bo: 0b01100,
                        bi: 2,
                        offset: 8,
                        aa: false,
                        link: false,
                    }),
                    kill(9),
                    std_r1(9),
                    kill(9),
                    blr,
                ],
            ),
            vec![],
            true,
        ),
        (
            "an and",
            built(
                9,
                0x3005,
                &[
                    word(PpuInstruction::And {
                        ra: 3,
                        rs: 3,
                        rb: 9,
                        rc: false,
                    }),
                    kill(9),
                    blr,
                ],
            ),
            vec![],
            true,
        ),
        (
            "an mtctr",
            built(
                9,
                0x3005,
                &[word(PpuInstruction::Mtctr { rs: 9 }), kill(9), blr],
            ),
            vec![],
            true,
        ),
        (
            "the base and the index of loads",
            built(
                9,
                0x3005,
                &[
                    word(PpuInstruction::Lwzx {
                        rt: 3,
                        ra: 4,
                        rb: 9,
                    }),
                    word(PpuInstruction::Ld {
                        rt: 5,
                        ra: 9,
                        imm: 8,
                    }),
                    kill(9),
                    blr,
                ],
            ),
            vec![],
            false,
        ),
    ]
}

/// The builder builds 0x3005, whose real address is the window's `nop`.
/// The vector's real-mode `bctr` enters the word at the real address of
/// each constant that can escape. That path enters the window's `sc`
/// with r11 unset.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_constant_names_its_real_address_only_when_it_can_escape() {
    let rows = real_alias_rows();
    assert_eq!(rows.len(), 17);
    for (name, builder, routine, escapes) in rows {
        let mut segments = vec![
            loaded_bctr(),
            window(&[]),
            code(BUILDER, &builder),
            pointers(&[BUILDER]),
        ];
        if !routine.is_empty() {
            segments.push(code(ROUTINE, &routine));
        }
        let expected = if escapes { None } else { Some(75) };
        assert_eq!(ordinals(0, &segments), [(SC, expected)], "{name}");
    }
}

/// The table: one entry that reaches KERNEL + 0x5004, the `nop` of the
/// window at KERNEL + 0x5000, and an [`END`] entry.
fn table() -> Segment {
    let bytes = [0x1004, END].into_iter().flat_map(u32::to_be_bytes);
    data_bytes(KERNEL + 0x4000, bytes.collect())
}

/// The builder builds 0x4000, whose real address holds a relative jump
/// table. Only a constant that can escape starts a table there, and the
/// table's entry enters the window's `nop` with r11 unset.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_constant_starts_a_jump_table_only_when_it_can_escape() {
    let rows: [(&str, Vec<u32>, bool); 2] = [
        (
            "a compare",
            built(3, 0x4000, &[cmpd(4, 3), li(3, 0), PPC_BLR]),
            false,
        ),
        (
            "a store",
            built(3, 0x4000, &[std_r1(3), li(3, 0), PPC_BLR]),
            true,
        ),
    ];
    for (name, builder, escapes) in rows {
        let segments = [
            code(BUILDER, &builder),
            table(),
            table_window(KERNEL + 0x5000),
            pointers(&[BUILDER]),
        ];
        let expected = if escapes { None } else { Some(74) };
        assert_eq!(
            ordinals(0, &segments),
            [(KERNEL + 0x5008, expected)],
            "{name}"
        );
    }
}

/// A builder below 4 GiB, whose `b` reaches 0x1_0000_6000 in 64-bit mode
/// and 0x6000 in 32-bit mode.
const LOW_BUILDER: u64 = 0xFFFF_F000;

/// The builder branches to 0x1_0000_6000, which a segment holds. In 32-bit
/// mode the branch reaches 0x6000, which no segment holds, so the walk
/// does not know that code and the constant escapes. A segment holds
/// KERNEL + 0x6000, a real form of 0x6000, and the walk does not take it
/// for 0x6000.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_constant_escapes_at_a_branch_whose_32_bit_target_no_segment_holds() {
    let to = 0x1_0000_6000u64;
    let from = LOW_BUILDER + 8;
    let offset = i32::try_from(to.wrapping_sub(from).cast_signed()).expect("in reach");
    let mut builder = build(9, 0x3005).to_vec();
    builder.push(word(PpuInstruction::B {
        offset,
        aa: false,
        link: false,
    }));
    let segments = [
        loaded_bctr(),
        window(&[]),
        code(LOW_BUILDER, &builder),
        code(to, &[li(9, 0), PPC_BLR]),
        code(BUILDER, &[li(9, 0), PPC_BLR]),
        pointers(&[LOW_BUILDER]),
    ];
    assert_eq!(ordinals(0, &segments), [(SC, None)]);
}
