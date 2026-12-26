//! Holds `gpu_attribute` to the audio driver's record of the 4.93 kernel in
//! [`GPU_DEVICE_CAPTURE`](cellgov_ps3_abi::lv1::gpu::GPU_DEVICE_CAPTURE).
//!
//! The record holds an interrupt thread only after a call that got an r3 of
//! 0, and the capture has that thread.
//!
//! Facts: `topic:lv1.gpu.4_93_kernel_s_audio_call_of_gpu_attribute`.

use super::tests::{opened, run};
use crate::group::gpu::device_map::console_tests::{captured, AUDIO};

/// The r5 of the audio driver's call, from the doublewords at +40 and +48
/// of its record [OFW-4.93 lv2_kernel a:0x800000000011959C-0x80000000001195C0].
fn audio_word(id: u64, bus_address: u64) -> u64 {
    0x0300_F000 | id & 0x7FF | (bus_address >> 28 & 0xFF) << 16
}

#[test]
fn the_register_write_that_the_console_took_from_the_audio_driver_is_taken() {
    let word = |offset| captured("audio.tsv", AUDIO + offset);
    assert_ne!(word(56), 0, "the driver has its interrupt thread");
    let r5 = audio_word(word(40), word(48));
    let mut state = opened();
    assert_eq!(run(&mut state, 0x100, 7, r5), 0);
    let words = &state.display().expect("the GPU is open").registers_88280;
    assert_eq!(*words, [(7, 0x0300_F001)].into());
    assert_eq!(audio_word(0xF801, 0x5A_3000_0000), 0x03A3_F001);
}
