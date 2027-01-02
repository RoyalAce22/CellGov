//! The ATA command of lv1's `storage_send_device_command` (hypercall 248)
//! to the disk, storage device 3, and the identification data of the disk
//! that CellGov declares.
//!
//! The caller gives lv1 a command block of [`ATA_BLOCK_BYTES`] bytes. lv1
//! copies the block when it starts the command, and sends its registers to
//! the disk.
//!
//! Facts: `topic:lv1.storage.disk_command`, `topic:lv1.storage.flash_command`.

/// The command id that sends an ATA command to the disk, from its
/// case-table entry [OFW-4.93 lv1 a:0x26EB94].
pub const ATA_COMMAND: u32 = 2;

/// The largest command id that the disk's dispatcher accepts
/// [OFW-4.93 lv1 a:0x26F75C].
pub const DISK_COMMAND_ID_MAX: u32 = 0x33;

/// The command ids that the disk's dispatcher accepts, one bit for each id
/// [OFW-4.93 lv1 a:0x26F764-0x26F788].
pub const DISK_COMMAND_ACCEPTED: u64 = 0x000E_01EE_1801_0004;

/// Whether the disk's dispatcher accepts the command id `command`, the low
/// word of the call's r4.
pub const fn disk_command_accepted(command: u32) -> bool {
    command <= DISK_COMMAND_ID_MAX && DISK_COMMAND_ACCEPTED & (1 << command) != 0
}

/// The bytes that lv1 copies from the command buffer
/// [OFW-4.93 lv1 a:0x26F3F4-0x26F534].
pub const ATA_BLOCK_BYTES: usize = 40;

/// The ATA command IDENTIFY DEVICE.
///
/// Facts: `lv1.storage.disk_command.identify_words`.
pub const IDENTIFY_DEVICE: u8 = 0xEC;

/// The length of the identification data of a disk.
///
/// Facts: `lv1.storage.disk_command.identify_words`.
pub const IDENTIFICATION_BYTES: usize = 512;

/// The fields of an ATA command block that CellGov reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtaBlock {
    /// The ATA command, the byte at +11.
    pub command: u8,
    /// The protocol of the data transfer, the word at +16.
    pub protocol: u32,
    /// The direction of the data transfer, the word at +20.
    pub direction: u32,
    /// The number of bytes that the command transfers, the word at +24.
    pub transfer_bytes: u32,
}

impl AtaBlock {
    /// Reads the fields of `block`.
    ///
    /// Facts: `lv1.storage.disk_command.block_layout`.
    pub fn read(block: &[u8; ATA_BLOCK_BYTES]) -> Self {
        let word = |at: usize| {
            u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
        };
        Self {
            command: block[11],
            protocol: word(16),
            direction: word(20),
            transfer_bytes: word(24),
        }
    }

    /// Whether the command reads the identification data of the disk by
    /// programmed I/O.
    pub const fn reads_identification(&self) -> bool {
        self.protocol == 1
            && self.direction == 1
            && self.transfer_bytes as usize == IDENTIFICATION_BYTES
    }
}

/// The serial number of the declared disk. CellGov invented it.
const SERIAL_NUMBER: &[u8] = b"CELLGOV";

/// The model name of the declared disk. CellGov invented it.
const MODEL_NAME: &[u8] = b"CellGov declared disk";

/// The identification data of the disk that CellGov declares, which has
/// `sectors` sectors, in the byte order of the transfer.
///
/// No value comes from the identification data of the console's own disk.
/// The data say:
/// - the device is an ATA disk that takes DMA transfers, logical block
///   addresses and 48-bit addresses;
/// - its logical and its physical sectors have 512 bytes;
/// - its size, which is `sectors`;
/// - its invented model name and its invented serial number.
///
/// Each other word is 0.
///
/// Facts: `lv1.storage.disk_command.identify_words`, `topic:lv2.ufs.mount`.
pub fn declared_identification(sectors: u64) -> [u8; IDENTIFICATION_BYTES] {
    let mut data = [0; IDENTIFICATION_BYTES];
    let mut put = |word: usize, value: u16| {
        data[2 * word..2 * word + 2].copy_from_slice(&value.to_le_bytes());
    };
    put(49, 0x0300);
    let short = sectors.min(0x0FFF_FFFF);
    for part in 0..2 {
        put(60 + part, (short >> (16 * part)) as u16);
    }
    put(83, 0x4400);
    put(86, 0x0400);
    for part in 0..4 {
        put(100 + part, (sectors >> (16 * part)) as u16);
    }
    put(106, 0x4000);
    for (first, words, text) in [(10, 10, SERIAL_NUMBER), (27, 20, MODEL_NAME)] {
        // The first character of each word is in its high byte.
        for word in 0..words {
            let at = |index: usize| text.get(index).copied().unwrap_or(b' ');
            put(
                first + word,
                u16::from_be_bytes([at(2 * word), at(2 * word + 1)]),
            );
        }
    }
    data
}

#[cfg(test)]
#[path = "tests/storage/disk_command_tests.rs"]
mod tests;
