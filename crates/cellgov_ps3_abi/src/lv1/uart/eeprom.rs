//! The GameOS kernel's request to lv1's update manager for one byte of
//! the EEPROM, with the reply that a source gives.

/// The offset of the caller's authority id, a big-endian doubleword, in the
/// request bytes of [`GAME_OS_EEPROM_DISPATCHER_REQUESTS`]
/// [OFW-4.93 lv2_kernel a:0x8000000000212fb4]
/// [OFW-4.93 lv2_kernel a:0x8000000000212eb4-0x8000000000212f60].
///
/// lv1's access check takes this id before a service gets the request
/// [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18].
pub const DISPATCHER_EEPROM_AUTHORITY_OFFSET: usize = 32;

/// The offset of the EEPROM offset, a big-endian word, in the request
/// bytes of [`GAME_OS_EEPROM_DISPATCHER_REQUESTS`]
/// [OFW-4.93 lv2_kernel a:0x8000000000221e88-0x8000000000221eb0].
///
/// The reply holds the same word at the same offset
/// [OFW-4.93 lv1 a:0x4FDE58-0x4FDE74] [OFW-4.93 lv1 a:0x5279C4].
pub const DISPATCHER_EEPROM_OFFSET_OFFSET: usize = 40;

/// The offset of the EEPROM byte in the reply bytes of a request of
/// [`GAME_OS_EEPROM_DISPATCHER_REQUESTS`]
/// [OFW-4.93 lv1 a:0x4FDE58-0x4FDE88]
/// [OFW-4.93 lv2_kernel a:0x8000000000221e2c-0x8000000000221e34].
pub const DISPATCHER_EEPROM_DATA_OFFSET: usize = 48;

/// The console capture of the flag that the 4.93 kernel sets only after a
/// reply with status 0 to its request for the EEPROM byte 0x48C0A.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const EEPROM_REPLY_CAPTURE: &str = "lv2_eeprom_flag_kept";

/// A request of the GameOS kernel for one byte of the EEPROM, and its
/// reply, at one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsEepromDispatcherRequest {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The service id that the request header gives.
    pub service: u32,
    /// The request id that the request bytes start with.
    pub request: u64,
    /// The authority id at [`DISPATCHER_EEPROM_AUTHORITY_OFFSET`].
    pub authority: u64,
    /// The EEPROM offset at [`DISPATCHER_EEPROM_OFFSET_OFFSET`].
    pub offset: u32,
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at
    /// [`DISPATCHER_REPLY_STATUS_OFFSET`](super::DISPATCHER_REPLY_STATUS_OFFSET).
    pub status: u32,
    /// The EEPROM byte at [`DISPATCHER_EEPROM_DATA_OFFSET`].
    pub value: u8,
}

/// Each EEPROM request whose reply a source gives.
///
/// At 4.93, the kernel's class sets the request id 0x600B and the service id
/// 0x6000 [OFW-4.93 lv2_kernel a:0x80000000002214c8-0x80000000002214d8].
/// Its size function gives 0x38 as both counts
/// [OFW-4.93 lv2_kernel a:0x8000000000221edc-0x8000000000221ee0]. One getter
/// of the kernel asks for the offset 0x48C0A with the authority id
/// 0x1050000003000001
/// [OFW-4.93 lv2_kernel a:0x800000000004fadc-0x800000000004fafc].
///
/// The capture [`EEPROM_REPLY_CAPTURE`] gives the status, for that
/// authority id alone. No image read gives the byte: it is the value in a
/// private backup of the reference console.
///
/// Facts: `topic:lv1.uart.kernel_s_eeprom_request`.
pub const GAME_OS_EEPROM_DISPATCHER_REQUESTS: &[GameOsEepromDispatcherRequest] =
    &[GameOsEepromDispatcherRequest {
        firmware: "4.93",
        service: 0x6000,
        request: 0x600B,
        authority: 0x1050_0000_0300_0001,
        offset: 0x48C0A,
        bytes: 0x38,
        status: 0,
        value: 0xFF,
    }];

/// The EEPROM request `request` of service `service` at the firmware
/// version `firmware`, or `None` when no source gives its reply.
///
/// The caller compares the row's `authority` and `offset` with the
/// request's. The reply holds only for that authority id and that EEPROM
/// offset.
pub fn game_os_eeprom_dispatcher_request(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsEepromDispatcherRequest> {
    GAME_OS_EEPROM_DISPATCHER_REQUESTS
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}
