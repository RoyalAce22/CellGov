//! The Port Power Control bit of the EHCI controllers, held to the console
//! capture of HCSPARAMS of the controller of device 1 of bus 1.

use super::*;
use crate::lv1::boot_record_capture::captured_doubleword_in;

/// The reads of the capture's frame: eleven locator words, then the
/// controller read.
const READS: usize = 12;

/// The kernel's record of the mapping of the device 1 controller's
/// region. It holds the bus address at +48 and the effective address at
/// +56 (`lv2_device_register_copies`).
const MAPPING_RECORD: u64 = 0x8000_0000_004A_CA00;

/// The doubleword at `address` in the capture.
fn captured(address: u64) -> u64 {
    captured_doubleword_in(EHCI_HCSPARAMS_CAPTURE, READS, address)
}

/// The shipped row of the 4.93 controller of device `device` of bus 1.
fn controller(device: u64) -> EhciController {
    *EHCI_CONTROLLERS
        .iter()
        .find(|c| (c.firmware, c.bus, c.device) == ("4.93", 1, device))
        .expect("a 4.93 controller row")
}

/// The capability registers word at +0 and HCSPARAMS, from the
/// capture's read of the first doubleword of the device 1 region.
fn captured_words() -> (u32, u32) {
    let region = captured(MAPPING_RECORD + 48);
    assert_eq!(region, controller(1).region);
    let doubleword = captured(captured(MAPPING_RECORD + 56));
    // The high word is the word at +0; the low word is HCSPARAMS at +4.
    ((doubleword >> 32) as u32, doubleword as u32)
}

#[test]
fn the_captured_word_holds_the_capability_length_and_port_count_the_model_keeps() {
    let (word_0, hcsparams) = captured_words();
    // [EHCI p:13 s:2.2] CAPLENGTH is the byte at +0.
    assert_eq!(u64::from(word_0 & 0xFF), controller(1).operational);
    // [EHCI p:15 s:2.2.3] N_PORTS is bits 3:0.
    assert_eq!(usize::try_from(hcsparams & 0xF).unwrap(), EHCI_PORTS);
}

#[test]
fn each_controllers_port_power_control_is_the_captured_bit_or_unknown() {
    let (_, hcsparams) = captured_words();
    // [EHCI p:15 s:2.2.3] PPC is bit 4. The captured word also holds bits
    // 1, 9 and 12, so only this check tells bit 4 from them.
    assert_eq!(HCSPARAMS_PPC, 0x10);
    // (device, PPC that the model declares)
    let cases = [(1, Some(hcsparams & HCSPARAMS_PPC != 0)), (2, None)];
    assert_eq!(cases.len(), EHCI_CONTROLLERS.len());
    for (device, ppc) in cases {
        assert_eq!(controller(device).port_power_control, ppc, "{device}");
    }
    assert_eq!(controller(1).port_power_control, Some(true));
}
