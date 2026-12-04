use super::*;

#[test]
fn a_reachability_map_shorter_than_the_code_leaves_the_tail_unreachable() {
    let mut elf = vec![0u8; 0x2000];
    elf[0x10f8..0x1100].copy_from_slice(&0x2200u64.to_be_bytes());
    elf[0x1200..0x1204].copy_from_slice(&(-4i32).to_be_bytes());
    elf[0x1204..0x1208].copy_from_slice(&(-4i32).to_be_bytes());
    elf[0x1208..0x120c].copy_from_slice(&8i32.to_be_bytes());
    let segments = [LoadSegment {
        index: 0,
        file_offset: 0x1000,
        vaddr: 0x2000,
        filesz: 0x1000,
        memsz: 0x1000,
        executable: false,
        writable: true,
        readable: true,
    }];
    let decoded = vec![
        Some(PpuInstruction::Cmpldi {
            bf: 7,
            ra: 29,
            imm: 1,
        }),
        Some(PpuInstruction::Bc {
            bo: 12,
            bi: 29,
            offset: 8,
            aa: false,
            link: false,
        }),
        Some(PpuInstruction::Ld {
            rt: 11,
            ra: 2,
            imm: -8,
        }),
        Some(PpuInstruction::Rldicr {
            ra: 9,
            rs: 29,
            sh: 2,
            me: 61,
            rc: false,
        }),
        Some(PpuInstruction::Lwzx {
            rt: 0,
            ra: 9,
            rb: 11,
        }),
        Some(PpuInstruction::Extsw {
            ra: 0,
            rs: 0,
            rc: false,
        }),
        Some(PpuInstruction::Add {
            rt: 0,
            ra: 0,
            rb: 11,
            oe: false,
            rc: false,
        }),
        Some(PpuInstruction::Mtctr { rs: 0 }),
        Some(PpuInstruction::Bcctr {
            bo: 20,
            bi: 0,
            link: false,
        }),
    ];
    let selector = Linear {
        slot: 0,
        delta: -0x2001,
    };
    let full = vec![true; decoded.len()];
    assert!(
        jump_table_after(&elf, &segments, 0x2100, &decoded, &full, 0, 29, selector, 2).is_some()
    );

    let short = vec![true; decoded.len() - 1];
    assert_eq!(
        jump_table_after(&elf, &segments, 0x2100, &decoded, &short, 0, 29, selector, 2),
        None
    );
}
