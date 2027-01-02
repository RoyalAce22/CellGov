//! A census stop at an access to a physical SPU's area names the part of
//! the area, the SPU, each address of the access and the cause.

use cellgov_boot::kernel::{SpeAreaAccess, SpeAreaCause};
use cellgov_core::SpuAreaRefusal;

use super::tests::stop_text;
use cellgov_boot::kernel::KernelRunStop;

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
    // The problem state area is at 0x40000 of the area, and the privilege 2
    // area at 0x60000 [CBE-Handbook p:122 s:5.1].
    let cases = [
        (
            0x0,
            None,
            UNMODELLED,
            "offset 0x0 of the local store",
            "",
            None,
        ),
        (
            0x3_FFFC,
            PC,
            UNMODELLED,
            "offset 0x3fffc of the local store",
            AT_PC,
            None,
        ),
        (
            0x4_0000,
            PC,
            UNMODELLED,
            "offset 0x0 of the problem state area",
            AT_PC,
            None,
        ),
        (
            0x4_401C,
            Some(0x8000_0000_0004_3D2C),
            SpeAreaCause::Refused(SpuAreaRefusal::RunRequest(2)),
            "offset 0x401c of the problem state area",
            " at pc 0x8000000000043d2c",
            Some("a store of 0x2 to SPU_RunCntl, which asks the SPU to change its isolated state"),
        ),
        (
            0x5_FFFC,
            PC,
            UNMODELLED,
            "offset 0x1fffc of the problem state area",
            AT_PC,
            None,
        ),
        (
            0x6_0000,
            PC,
            UNMODELLED,
            "offset 0x0 of the priv2 area",
            AT_PC,
            None,
        ),
        (
            0x6_1108,
            PC,
            UNMODELLED,
            "offset 0x1108 of the priv2 area",
            AT_PC,
            None,
        ),
    ];
    for (offset, pc, cause, part, at, why) in cases {
        // A refused access has no EA.
        let ea = (cause == UNMODELLED).then_some(0x8000_0000_E030_0000 + offset);
        let named = ea.map_or(String::new(), |ea| format!(", EA 0x{ea:016x}"));
        let (gap, case) = match why {
            Some(why) => (
                "a change of the isolated state of an SPU",
                format!("{why}, at {part}"),
            ),
            None => ("a byte of an SPU's area", part.to_string()),
        };
        assert_eq!(
            text(cause, offset, pc, ea),
            format!(
                "Fatal spu: Stopped: not modelled: {gap}\n\
                 Debug spu: {case} of physical SPU 3\n\
                 Debug spu: hardware thread 1{at}, real address 0x{:x}{named}",
                0x200_0008_0000 + offset,
            ),
            "{offset:#x} pc {pc:x?}"
        );
    }
}
