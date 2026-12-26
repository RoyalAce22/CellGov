use super::*;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The `sc` of a 4.93 kernel read of each node whose source is the EEPROM
/// backup, with the last two key words that the kernel builds.
///
/// The sources of the rows:
/// - `ss.param.fself.control`: [OFW-4.93 lv2_kernel a:0x8000000000050B64-0x8000000000050BD8];
/// - `ss.param.hddcopy.mode`: [OFW-4.93 lv2_kernel a:0x8000000000050E4C-0x8000000000050EBC];
/// - `ss.param.recover.mode`: [OFW-4.93 lv2_kernel a:0x8000000000050EFC-0x8000000000050F40].
const READS: [(u64, [u64; 2]); 3] = [
    (
        0x8000_0000_0005_0bd8,
        [0x6673_656c_6600_0000, 0x636f_6e74_726f_6c00],
    ),
    (
        0x8000_0000_0005_0ebc,
        [0x6864_6463_6f70_7900, 0x6d6f_6465_0000_0000],
    ),
    (
        0x8000_0000_0005_0f40,
        [0x7265_636f_7665_7200, 0x6d6f_6465_0000_0000],
    ),
];

#[test]
fn a_4_93_read_of_an_eeprom_node_answers_0xff_and_0_and_another_firmware_refuses_it() {
    for (pc, [n3, n4]) in READS {
        let request = HypercallRequest {
            unit: UnitId::new(0),
            number: 91,
            inputs: [1, 0x7373_0000, 0x7061_7261_6d00_0000, n3, n4, 0, 0, 0],
            pc,
            lr: 0,
            thread: Some(0),
            problem_state: false,
            tick: GuestTicks::ZERO,
            time_base: 0,
        };
        // The update manager writes the byte as v1 and 0 as v2, for example at
        // [OFW-4.93 lv1 a:0x4F4DB8-0x4F4DF4]. The console's bytes are 0xFF.
        assert_eq!(
            node_read(&request, Some("4.93")),
            (
                HypercallDisposition::Answered(HypercallAnswer::success([0xFF, 0])),
                ReadBasis::Node
            ),
            "{pc:#x}"
        );
        for firmware in ["1.50", "1.94", "3.70"] {
            assert_eq!(
                node_read(&request, Some(firmware)),
                unsourced(key_of(&request), &request),
                "{pc:#x} at {firmware}"
            );
        }
    }
}
