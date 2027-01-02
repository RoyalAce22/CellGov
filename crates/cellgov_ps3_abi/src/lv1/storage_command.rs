//! lv1's `storage_send_device_command` (hypercall 248): the statuses of
//! the commands it refuses, the controller query that it starts on the
//! storage device of type 5, and the flush of the flash device.
//!
//! A command that the command method refuses leaves the freed tag in r4.
//! The reply's status and the three words of a controller query come from
//! the drive. [`super::storage_packet`] has the drive that CellGov declares.
//!
//! Facts: `hcall:storage_send_device_command`, `topic:lv1.storage.device_of_type_5`,
//! `topic:lv1.storage.request_method`, `topic:lv1.storage.command_dispatcher`,
//! `topic:lv1.storage.controller_query`, `topic:lv1.storage.controller_query_s_state_after_boot`,
//! `topic:lv1.storage.flash_command`.

use super::status::{
    LV1_BUSY, LV1_DENIED_BY_POLICY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_WRONG_STATE,
};

/// The ID in the microtest suite of the console capture of lv1's policy
/// table and of device 2's command ring, controller and request tags.
pub const CONTROLLER_QUERY_CAPTURE: &str = "lv1_storage_controller_query";

/// The handler of hypercall 248 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageCommandHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_send_device_command` handler.
    pub handler: u32,
    /// The id of the storage device that takes the controller query.
    pub query_device: u64,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 248 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const STORAGE_COMMAND_HANDLERS: &[StorageCommandHandler] = &[StorageCommandHandler {
    firmware: "4.93",
    handler: 0x30_94E4,
    query_device: super::storage_packet::DRIVE_DEVICE_ID,
}];

const _: () = {
    let mut row = 0;
    while row < STORAGE_COMMAND_HANDLERS.len() {
        assert!(
            STORAGE_COMMAND_HANDLERS[row].query_device == super::storage_packet::DRIVE_DEVICE_ID,
            "the lv1 storage state holds its device commands in one ring, the drive's"
        );
        row += 1;
    }
};

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn storage_command_handler(firmware: &str) -> Option<&'static StorageCommandHandler> {
    STORAGE_COMMAND_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The status of a command to a device that does not exist:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x251CD8].
///
/// At 4.93, `devices.tsv` of
/// [`super::storage_registration::REGISTRATION_CAPTURE`] reads a null
/// object pointer for devices 5 and 6.
pub const SEND_COMMAND_NO_DEVICE_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a command to a device that the partition did not open:
/// `LV1_WRONG_STATE` (-11) [OFW-4.93 lv1 a:0x251C98].
pub const SEND_COMMAND_NOT_READY_STATUS: i64 = LV1_WRONG_STATE;

/// The number of request tags of a storage device object, one bit for
/// each tag at +2680 [OFW-4.93 lv1 a:0x25398C-0x2539CC].
pub const SEND_COMMAND_TAGS: u8 = 16;

/// The status of a command while requests hold each tag of the device,
/// or while commands fill each slot of its command ring: `LV1_BUSY` (-9)
/// [OFW-4.93 lv1 a:0x2539C8] [OFW-4.93 lv1 a:0x272DA8].
pub const SEND_COMMAND_TAGS_FULL_STATUS: i64 = LV1_BUSY;

/// The largest command id that the dispatcher accepts
/// [OFW-4.93 lv1 a:0x272C7C].
pub const SEND_COMMAND_ID_MAX: u32 = 0x30;

/// The command ids that the dispatcher accepts, one bit for each id
/// [OFW-4.93 lv1 a:0x272C84-0x272CA8].
pub const SEND_COMMAND_ACCEPTED: u64 = 0x0001_02D2_1E1B_0006;

/// Whether the dispatcher accepts the command id `command`, the low
/// word of the call's r4.
pub const fn command_accepted(command: u32) -> bool {
    command <= SEND_COMMAND_ID_MAX && SEND_COMMAND_ACCEPTED & (1 << command) != 0
}

/// The status of a command id that the dispatcher or the flash device
/// refuses, or of a command buffer that the translation refuses:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x272CAC]
/// [OFW-4.93 lv1 a:0x25D78C].
pub const SEND_COMMAND_BAD_REQUEST_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a command that lv1's policy refuses to the partition:
/// `LV1_DENIED_BY_POLICY` (-4) [OFW-4.93 lv1 a:0x272FB4].
pub const SEND_COMMAND_DENIED_STATUS: i64 = LV1_DENIED_BY_POLICY;

/// The command id of the controller query, from its case-table entry
/// [OFW-4.93 lv1 a:0x272220].
pub const CONTROLLER_QUERY_COMMAND: u32 = 0x1A;

/// The command id that makes the disk write its cache to the medium. It is
/// the only command that lv1 accepts for the flash device, whose sectors
/// are on a disk of type 0 [OFW-4.93 lv1 a:0x25D768-0x25D7C0]
/// [OFW-4.93 lv1 a:0x26D9D0-0x26D9D4].
///
/// For this command, the disk sends the ATA flush command 0xEA or 0xE7
/// [OFW-4.93 lv1 a:0x26F110-0x26F13C] [OFW-4.93 lv1 a:0x26F374-0x26F394]
/// [OFW-4.93 lv1 a:0x25EB6C-0x25EB78] [OFW-4.93 lv1 a:0x25EBCC-0x25EBD4].
pub const FLUSH_COMMAND: u32 = 0x31;

/// The smallest data length of a controller query: three 32-bit words
/// [OFW-4.93 lv1 a:0x272990-0x272994].
pub const CONTROLLER_QUERY_DATA_BYTES: u64 = 12;

/// The status with which lv1 completes a controller query whose data
/// buffer is short or untranslated [OFW-4.93 lv1 a:0x27227C].
pub const CONTROLLER_QUERY_BAD_DATA_COMPLETION: u64 = 0x0205_0000;

/// The status with which lv1 completes a controller query while the
/// controller is busy [OFW-4.93 lv1 a:0x25F8B4].
pub const CONTROLLER_BUSY_COMPLETION: u64 = 0x0200_0000;

#[cfg(test)]
#[path = "tests/storage/storage_command_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/storage/storage_command_console_tests.rs"]
mod console_tests;
