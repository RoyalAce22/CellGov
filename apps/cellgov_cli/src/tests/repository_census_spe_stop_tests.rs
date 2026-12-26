//! A census stop at an access to a physical SPU's area names the part of
//! the area, the SPU and each address of the access.

use super::*;

/// The stop at `offset` in the area of the physical SPU 3, which starts at
/// real address 0x20000080000.
fn text(offset: u64, pc: Option<u64>) -> String {
    stop_text(&KernelRunStop::SpeArea(SpeAreaAccess {
        thread: 1,
        pc,
        spu: 3,
        offset,
        real: 0x200_0008_0000 + offset,
        ea: 0x8000_0000_E030_0000 + offset,
    }))
}

#[test]
fn an_spe_area_stop_names_the_part_the_spu_and_each_address() {
    const PC: Option<u64> = Some(0x8000_0000_0003_7E64);
    const AT_PC: &str = " at pc 0x8000000000037e64";
    // The problem state area is at 0x40000 of the area, and the privilege 2
    // area at 0x60000 [CBE-Handbook p:122 s:5.1].
    let cases = [
        (0x0, None, "offset 0x0 of the local store", ""),
        (0x3_FFFC, PC, "offset 0x3fffc of the local store", AT_PC),
        (0x4_0000, PC, "offset 0x0 of the problem state area", AT_PC),
        (
            0x5_FFFC,
            PC,
            "offset 0x1fffc of the problem state area",
            AT_PC,
        ),
        (0x6_0000, PC, "offset 0x0 of the priv2 area", AT_PC),
        (0x6_1108, PC, "offset 0x1108 of the priv2 area", AT_PC),
    ];
    for (offset, pc, part, at) in cases {
        assert_eq!(
            text(offset, pc),
            format!(
                "an access to {part} of physical SPU 3, real address 0x{:x} and EA 0x{:016x}, \
                 by hardware thread 1{at}, behind which CellGov holds no SPU",
                0x200_0008_0000 + offset,
                0x8000_0000_E030_0000 + offset
            ),
            "{offset:#x} pc {pc:x?}"
        );
    }
}
