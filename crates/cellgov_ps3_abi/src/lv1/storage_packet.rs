//! The packet command of lv1's `storage_send_device_command` (hypercall
//! 248) to the Blu-ray drive, storage device 2, and the statuses that lv1
//! gives the partition for a packet that the drive refuses.
//!
//! The caller gives lv1 a packet block of [`PACKET_BLOCK_BYTES`] bytes.
//! lv1 copies the block when it starts the command, sends the packet to
//! the drive, and asks the drive for its sense data after an error.
//!
//! Facts: `topic:lv1.storage.packet_command`, `topic:lv1.storage.declared_drive`.

/// The id of the Blu-ray drive on the storage bus.
pub const DRIVE_DEVICE_ID: u64 = 2;

/// The command id that sends a packet to the drive, from its case-table
/// entry [OFW-4.93 lv1 a:0x2721BC].
pub const PACKET_COMMAND: u32 = 1;

/// The smallest command length of a packet command
/// [OFW-4.93 lv1 a:0x272340-0x272344].
pub const PACKET_BLOCK_BYTES: usize = 56;

/// The length of a whole packet, which lv1 gives its own packets
/// [OFW-4.93 lv1 a:0x268834-0x268840].
///
/// lv1 clears 12 bytes and copies the packet over them, in the length that
/// the block names [OFW-4.93 lv1 a:0x268D60-0x268DB4]. It sends the drive
/// the same length, in halfwords [OFW-4.93 lv1 a:0x266AC0-0x266AD0]
/// [OFW-4.93 lv1 a:0x267908-0x267974].
pub const PACKET_BYTES: u32 = 12;

/// The operation code of the REPORT KEY packet.
///
/// Facts: `topic:lv1.storage.declared_drive`.
pub const REPORT_KEY: u8 = 0xA4;

/// The key class of the REPORT KEY packet that `vsh.self` sends. The MMC-6
/// standard reserves the class.
///
/// Facts: `topic:lv1.storage.declared_drive`.
pub const VENDOR_KEY_CLASS: u8 = 0xE0;

/// The fields of a packet block that CellGov reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketBlock {
    /// Byte 0 of the packet.
    pub operation: u8,
    /// Byte 7 of the packet, the key class of a REPORT KEY packet.
    pub key_class: u8,
    /// The length of the packet, the word at +32.
    pub packet_bytes: u32,
    /// The number of bytes that the packet transfers: the low word of the
    /// product of the words at +36 and +40.
    pub transfer_bytes: u32,
    /// The protocol of the data transfer, the word at +44.
    pub protocol: u32,
    /// The direction of the data transfer, the word at +48
    /// [OFW-4.93 lv1 a:0x268DD4-0x268DE0]. The direction 1 is from the
    /// drive, as in lv1's own query [OFW-4.93 lv1 a:0x268844].
    pub direction: u32,
}

impl PacketBlock {
    /// Reads the fields of `block`.
    ///
    /// Facts: `topic:lv1.storage.packet_command`.
    pub fn read(block: &[u8; PACKET_BLOCK_BYTES]) -> Self {
        let word = |at: usize| {
            u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
        };
        Self {
            operation: block[0],
            key_class: block[7],
            packet_bytes: word(32),
            transfer_bytes: word(36).wrapping_mul(word(40)),
            protocol: word(44),
            direction: word(48),
        }
    }

    /// Whether the packet transfers data, by programmed I/O (1 and 2) or by
    /// DMA (3). For each of them, lv1 needs a DMA mapping of the data buffer
    /// [OFW-4.93 lv1 a:0x2616A8-0x2616C8] [OFW-4.93 lv1 a:0x26171C-0x261798].
    pub const fn transfers_data(&self) -> bool {
        matches!(self.protocol, 1..=3)
    }

    /// Whether the packet is a DMA transfer whose direction is not from the
    /// drive. lv1 gives the drive the direction of a DMA transfer with the
    /// command that carries the packet [OFW-4.93 lv1 a:0x266CB8-0x266CEC].
    pub const fn is_dma_not_from_drive(&self) -> bool {
        self.protocol == 3 && self.direction != 1
    }
}

/// The status that lv1 gives a packet command whose drive reports the
/// sense key `key` with the additional sense code `code` and its
/// qualifier `qualifier`.
///
/// lv1 has another status for a key, a code and a qualifier that are all 0
/// [OFW-4.93 lv1 a:0x263F04-0x263F38].
pub const fn sense_status(key: u8, code: u8, qualifier: u8) -> u64 {
    0x0200_0000 | ((key as u64 & 0xF) << 16) | ((code as u64) << 8) | qualifier as u64
}

/// The status of a packet with a reserved value in a field: the sense key
/// 5, ILLEGAL REQUEST, with the code 24h and the qualifier 0, INVALID FIELD
/// IN CDB.
///
/// Facts: `topic:lv1.storage.declared_drive`.
pub const INVALID_PACKET_FIELD_COMPLETION: u64 = sense_status(5, 0x24, 0);

/// The three words that lv1 makes of the reply of the drive that CellGov
/// declares to a controller query: the media event, whether media are
/// present, and whether the tray is open.
///
/// The declared drive holds no disc, its tray is closed, and it has no
/// event to report. The words do not describe the console's drive.
///
/// Facts: `topic:lv1.storage.declared_drive`.
pub const DECLARED_QUERY_REPLY: [u32; 3] = [0, 0, 0];

#[cfg(test)]
#[path = "tests/storage/storage_packet_tests.rs"]
mod tests;
