//! A census stop at an access to a physical SPU's area names the part of
//! the area, the SPU, each address of the access and the cause.

use cellgov_core::SpuAreaRefusal;

use super::*;

/// The stop at `offset` in the area of the physical SPU 3, which starts at
/// real address 0x20000080000.
fn text(cause: SpeAreaCause, offset: u64, pc: Option<u64>, ea: Option<u64>) -> String {
    stop_text(&KernelRunStop::SpeArea(SpeAreaAccess {
        cause,
        thread: 1,
        pc,
        spu: 3,
        offset,
        real: 0x200_0008_0000 + offset,
        ea,
    }))
}

#[test]
fn an_spe_area_stop_names_the_part_the_spu_and_each_address() {
    const PC: Option<u64> = Some(0x8000_0000_0003_7E64);
    const AT_PC: &str = " at pc 0x8000000000037e64";
    const UNMODELLED: SpeAreaCause = SpeAreaCause::Unmodelled;
    const NONE_THERE: &str = "no register there is modelled";
    // The problem state area is at 0x40000 of the area, and the privilege 2
    // area at 0x60000 [CBE-Handbook p:122 s:5.1].
    let cases = [
        (
            0x0,
            None,
            UNMODELLED,
            "offset 0x0 of the local store",
            "",
            NONE_THERE,
        ),
        (
            0x3_FFFC,
            PC,
            UNMODELLED,
            "offset 0x3fffc of the local store",
            AT_PC,
            NONE_THERE,
        ),
        (
            0x4_0000,
            PC,
            UNMODELLED,
            "offset 0x0 of the problem state area",
            AT_PC,
            NONE_THERE,
        ),
        (
            0x4_401C,
            Some(0x8000_0000_0004_3D2C),
            SpeAreaCause::Refused(SpuAreaRefusal::RunRequest(1)),
            "offset 0x401c of the problem state area",
            " at pc 0x8000000000043d2c",
            "a store of 0x1 to SPU_RunCntl asks the SPU to run or to change its isolated \
             state, which CellGov does not do",
        ),
        (
            0x5_FFFC,
            PC,
            UNMODELLED,
            "offset 0x1fffc of the problem state area",
            AT_PC,
            NONE_THERE,
        ),
        (
            0x6_0000,
            PC,
            UNMODELLED,
            "offset 0x0 of the priv2 area",
            AT_PC,
            NONE_THERE,
        ),
        (
            0x6_1108,
            PC,
            UNMODELLED,
            "offset 0x1108 of the priv2 area",
            AT_PC,
            NONE_THERE,
        ),
    ];
    for (offset, pc, cause, part, at, why) in cases {
        // A refused access has no EA.
        let ea = (cause == UNMODELLED).then_some(0x8000_0000_E030_0000 + offset);
        let named = ea.map_or(String::new(), |ea| format!(" and EA 0x{ea:016x}"));
        assert_eq!(
            text(cause, offset, pc, ea),
            format!(
                "an access to {part} of physical SPU 3, real address 0x{:x}{named}, \
                 by hardware thread 1{at}: {why}",
                0x200_0008_0000 + offset,
            ),
            "{offset:#x} pc {pc:x?}"
        );
    }
}
