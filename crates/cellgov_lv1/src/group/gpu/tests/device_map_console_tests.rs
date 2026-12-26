//! Holds `gpu_device_map` to the records of the 4.93 kernel's calls in
//! [`GPU_DEVICE_CAPTURE`].
//!
//! Facts: `topic:lv1.gpu.4_93_kernel_s_calls_of_gpu_device_map`.

use super::tests::{opened, run};
use cellgov_ps3_abi::lv1::gpu::GPU_DEVICE_CAPTURE;

/// The address of the record of the kernel's table for device 8
/// [OFW-4.93 lv2_kernel a:0x800000000034C270].
const DEVICE_8: u64 = 0x8000_0000_0040_79A0 + 8 * 32;

/// The address of the audio driver's record
/// [OFW-4.93 lv2_kernel a:0x800000000034D848].
pub(in crate::group::gpu) const AUDIO: u64 = 0x8000_0000_0040_EBF8;

/// The doubleword that the capture's file `name` holds for `address`.
pub(in crate::group::gpu) fn captured(name: &str, address: u64) -> u64 {
    let path = cellgov_micro_suite::required_peek!(GPU_DEVICE_CAPTURE, name);
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let row: Vec<_> = text
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row[0] == format!("{address:#018x}"))
        .expect("a row for the address");
    assert_eq!(row[1..3], ["2", "yes"], "both reads agree: {address:#x}");
    u64::from_str_radix(row[3].trim_start_matches("0x"), 16).expect("a hexadecimal value")
}

/// The counter value in the captured address of device 8, less 1.
const TAKEN: u64 = 0x54;

#[test]
fn device_8_gets_the_address_and_the_size_that_the_console_gave_the_kernel() {
    let word = |offset| captured("devices.tsv", DEVICE_8 + offset);
    assert_eq!(word(0) >> 56, 1, "the kernel holds the device mapped");
    assert_eq!(run(&mut opened(TAKEN), 8), (0, word(16), word(8)));
}

#[test]
fn devices_1_and_2_get_the_sizes_that_the_console_gave_the_audio_driver() {
    for (device, offset) in [(1, 24), (2, 32)] {
        let size = captured("audio.tsv", AUDIO + offset);
        let (r3, _, r5) = run(&mut opened(TAKEN), device);
        assert_eq!((r3, r5), (0, size), "{device}");
    }
}
