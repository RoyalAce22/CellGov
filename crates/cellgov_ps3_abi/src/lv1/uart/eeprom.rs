//! The requests of GameOS to lv1's update manager for one byte of the
//! EEPROM, and the bytes that a source gives.

use super::{DispatcherAccess, EEPROM_ACCESS_RULES};

/// The offset of the EEPROM offset, a big-endian word, in the request
/// bytes of [`GAME_OS_EEPROM_DISPATCHER_REQUESTS`]
/// [OFW-4.93 lv2_kernel a:0x8000000000221e88-0x8000000000221eb0]
/// [OFW-4.93 lv2_kernel a:0x8000000000221d70-0x8000000000221d98].
///
/// The reply holds the same word at the same offset
/// [OFW-4.93 lv1 a:0x4FDE58-0x4FDE74] [OFW-4.93 lv1 a:0x4FDC18-0x4FDC34]
/// [OFW-4.93 lv1 a:0x5279C4].
pub const DISPATCHER_EEPROM_OFFSET_OFFSET: usize = 40;

/// The offset of the EEPROM byte in these bytes of
/// [`GAME_OS_EEPROM_DISPATCHER_REQUESTS`]:
/// - the reply to a read [OFW-4.93 lv1 a:0x4FDE58-0x4FDE88]
///   [OFW-4.93 lv2_kernel a:0x8000000000221e2c-0x8000000000221e34];
/// - the request and the reply of a write
///   [OFW-4.93 lv2_kernel a:0x8000000000221d9c-0x8000000000221da4]
///   [OFW-4.93 lv1 a:0x4FDC18-0x4FDC48].
pub const DISPATCHER_EEPROM_DATA_OFFSET: usize = 48;

/// The console capture of the flag that the 4.93 kernel sets only after a
/// reply with status 0 to its request for the EEPROM byte 0x48C0A.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const EEPROM_REPLY_CAPTURE: &str = "lv2_eeprom_flag_kept";

/// What a request does with its EEPROM byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EepromAccess {
    /// The reply holds the byte.
    Read,
    /// The request holds the byte that lv1 writes.
    Write,
}

/// A request of GameOS for one byte of the EEPROM, at one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsEepromDispatcherRequest {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The service id that the request header gives.
    pub service: u32,
    /// The request id that the request bytes start with.
    pub request: u64,
    /// What the request does with the byte.
    pub kind: EepromAccess,
    /// The authority ids that lv1's access check permits.
    pub access: DispatcherAccess,
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at
    /// [`DISPATCHER_REPLY_STATUS_OFFSET`](super::DISPATCHER_REPLY_STATUS_OFFSET),
    /// for an offset of [`EEPROM_BYTES`].
    pub status: u32,
}

/// Each EEPROM request that CellGov answers.
///
/// At 4.93, the kernel's classes set these ids and give 0x38 as both
/// counts:
/// - the request id 0x600B and the service id 0x6000 for a read
///   [OFW-4.93 lv2_kernel a:0x80000000002214c8-0x80000000002214d8]
///   [OFW-4.93 lv2_kernel a:0x8000000000221edc-0x8000000000221ee0];
/// - the request id 0x600C and the service id 0x6000 for a write
///   [OFW-4.93 lv2_kernel a:0x8000000000221488-0x8000000000221498]
///   [OFW-4.93 lv2_kernel a:0x8000000000221dc4-0x8000000000221dc8].
///
/// The capture [`EEPROM_REPLY_CAPTURE`] gives the status of a read for the
/// kernel's authority id. The other ids of [`EEPROM_ACCESS_RULES`] get the
/// same status: lv1 only prints the ids of a read, and does not give them to
/// the worker that returns the status [OFW-4.93 lv1 a:0x528298-0x52832C]
/// [OFW-4.93 lv1 a:0x500068-0x500078].
///
/// The worker of a write gets the ids [OFW-4.93 lv1 a:0x500010-0x500038],
/// but uses them only for the offset 0x48C07
/// [OFW-4.93 lv1 a:0x4F5420-0x4F5468]. For an offset of [`EEPROM_BYTES`], it
/// returns the status of the system controller's write
/// [OFW-4.93 lv1 a:0x4F54C4-0x4F54F0]. CellGov's EEPROM takes each write, so
/// that status is 0.
///
/// Facts: `topic:lv1.uart.kernel_s_eeprom_request`,
/// `topic:lv1.uart.eeprom_write_request`,
/// `topic:lv1.uart.request_authority_ids`.
pub const GAME_OS_EEPROM_DISPATCHER_REQUESTS: &[GameOsEepromDispatcherRequest] = &[
    GameOsEepromDispatcherRequest {
        firmware: "4.93",
        service: 0x6000,
        request: 0x600B,
        kind: EepromAccess::Read,
        access: DispatcherAccess::Rules(EEPROM_ACCESS_RULES),
        bytes: 0x38,
        status: 0,
    },
    GameOsEepromDispatcherRequest {
        firmware: "4.93",
        service: 0x6000,
        request: 0x600C,
        kind: EepromAccess::Write,
        access: DispatcherAccess::Rules(EEPROM_ACCESS_RULES),
        bytes: 0x38,
        status: 0,
    },
];

/// The EEPROM request `request` of service `service` at the firmware
/// version `firmware`, or `None` when CellGov answers no such request.
///
/// The row holds only for an authority id that its `access` permits and
/// for an offset of [`EEPROM_BYTES`].
pub fn game_os_eeprom_dispatcher_request(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsEepromDispatcherRequest> {
    GAME_OS_EEPROM_DISPATCHER_REQUESTS
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}

/// One byte of the EEPROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EepromByte {
    /// The offset that a request gives.
    pub offset: u32,
    /// The byte before the partition writes it.
    pub value: u8,
    /// Whether a write of the byte through the update manager changes the
    /// byte and nothing else.
    ///
    /// Before and after the write, the update manager does more only for the
    /// offsets 0x48C07, 0x48C42 and 0x48C60
    /// [OFW-4.93 lv1 a:0x4F52BC-0x4F5568].
    pub plain_write: bool,
}

const fn plain(offset: u32, value: u8) -> EepromByte {
    EepromByte {
        offset,
        value,
        plain_write: true,
    }
}

/// Each EEPROM byte that CellGov serves, ascending.
///
/// The update manager permits these offsets for a read and for a write
/// [OFW-4.93 lv1 a:0x4F2C30-0x4F2D5C] [OFW-4.93 lv1 a:0x4F5170-0x4F52B8].
/// The offsets have these uses in GameOS:
/// - 0x48C0A: a getter of the kernel
///   [OFW-4.93 lv2_kernel a:0x800000000004fadc-0x800000000004fafc];
/// - 0x48C18 to 0x48C1B and 0x48C1C to 0x48C1F: two big-endian words of the
///   shell;
/// - 0x48C42: the byte of `ss.param.hddcopy.mode`. A write of it also
///   writes that repository node [OFW-4.93 lv1 a:0x4F552C-0x4F5548]
///   [OFW-4.93 lv1 a:0x4F4940-0x4F4A0C].
///
/// No image read gives a byte. Each one is the value in a private backup
/// of the reference console.
///
/// Facts: `topic:lv1.uart.eeprom_bytes`,
/// `lv1.uart.kernel_s_eeprom_request.console_byte`,
/// `lv1.repository.eeprom_flags.hddcopy_byte`.
pub const EEPROM_BYTES: &[EepromByte] = &[
    plain(0x48C0A, 0xFF),
    plain(0x48C18, 0),
    plain(0x48C19, 0),
    plain(0x48C1A, 0),
    plain(0x48C1B, 1),
    plain(0x48C1C, 0),
    plain(0x48C1D, 0),
    plain(0x48C1E, 0),
    plain(0x48C1F, 0),
    EepromByte {
        offset: 0x48C42,
        value: 0xFF,
        plain_write: false,
    },
];

/// The EEPROM byte at `offset`, or `None` when CellGov serves no such byte.
pub fn eeprom_byte(offset: u32) -> Option<&'static EepromByte> {
    EEPROM_BYTES.iter().find(|byte| byte.offset == offset)
}

#[cfg(test)]
#[path = "../tests/uart_eeprom_tests.rs"]
mod tests;
