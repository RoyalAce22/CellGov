//! The EEPROM bytes that the partition wrote through the update manager,
//! and the reply fields of an EEPROM request.
//!
//! A byte that the partition did not write has the value of
//! [`cellgov_ps3_abi::lv1::uart::EEPROM_BYTES`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::uart::{
    eeprom_byte, EepromAccess, GameOsEepromDispatcherRequest, DISPATCHER_EEPROM_DATA_OFFSET,
    DISPATCHER_EEPROM_OFFSET_OFFSET,
};

use super::registration::EEPROM_BYTE_SOURCE;
use super::reply::{Missing, Unserved, SIZE_PART};

/// The part of the reply to a request for an EEPROM byte that no source
/// gives.
pub(super) const EEPROM_OFFSET_PART: &str = "a reply for this EEPROM offset";

/// The refusal of a write of the EEPROM byte that is not
/// [plain](cellgov_ps3_abi::lv1::uart::EepromByte::plain_write)
/// [OFW-4.93 lv1 a:0x4F552C-0x4F5548].
///
/// Of [`cellgov_ps3_abi::lv1::uart::EEPROM_BYTES`], only the byte 0x48C42
/// is not plain. CellGov answers a read of the repository node with a
/// constant, so the node cannot take the written byte.
const EEPROM_SECOND_EFFECT_REFUSAL: &str =
    "a write of the EEPROM byte 0x48c42 through the update manager, after which lv1 writes the \
     same byte to the repository node ss.param.hddcopy.mode";

/// A byte that the partition wrote to the EEPROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EepromWrite {
    /// The EEPROM offset.
    pub offset: u32,
    /// The byte.
    pub value: u8,
}

/// Field 1: the byte. The offset is the object's key.
impl LaneValue for EepromWrite {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.value));
    }
}

/// The EEPROM bytes that differ from
/// [`cellgov_ps3_abi::lv1::uart::EEPROM_BYTES`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct WrittenBytes(BTreeMap<u32, u8>);

impl WrittenBytes {
    /// Keeps `write`. A write of the table's value removes the entry, so
    /// the state is the same for that byte and for a byte with no write.
    pub(super) fn set(&mut self, write: EepromWrite) {
        if eeprom_byte(write.offset).is_some_and(|byte| byte.value == write.value) {
            self.0.remove(&write.offset);
        } else {
            self.0.insert(write.offset, write.value);
        }
    }

    /// The byte at `offset`, when the partition changed it.
    fn get(&self, offset: u32) -> Option<u8> {
        self.0.get(&offset).copied()
    }

    /// The sync-state terms of the bytes, one object for each offset.
    pub(super) fn sync_term(&self) -> u128 {
        self.0.iter().fold(0u128, |sum, (&offset, &value)| {
            let write = EepromWrite { offset, value };
            sum.wrapping_add(lanes::value_term(
                EEPROM_BYTE_SOURCE,
                u64::from(offset),
                &write,
            ))
        })
    }
}

/// The reply fields of an EEPROM request.
pub(super) struct EepromReply {
    /// The status word.
    pub(super) status: u32,
    /// The byte at [`DISPATCHER_EEPROM_DATA_OFFSET`] of the reply.
    pub(super) value: u8,
    /// The byte that the request writes.
    pub(super) write: Option<EepromWrite>,
}

/// The reply fields of the request `body` of the table row `row`, after
/// the bytes `written`.
///
/// For an offset that `row` does not permit, the reply has the refused
/// status of `row` and the byte of the request, and writes no byte.
///
/// # Errors
///
/// Returns the [`Missing`] part in these cases:
/// - `body` ends before the end of its EEPROM offset;
/// - `body` ends before its byte, and the request writes a plain byte or its
///   offset is not permitted;
/// - `row` permits the offset, and it is not one of
///   [`cellgov_ps3_abi::lv1::uart::EEPROM_BYTES`].
///
/// Returns [`Unserved::Unmodelled`] when the request writes a byte whose
/// write changes more than the byte.
pub(super) fn eeprom_reply(
    row: &GameOsEepromDispatcherRequest,
    written: &WrittenBytes,
    body: &[u8],
) -> Result<EepromReply, Unserved> {
    let offset = body
        .get(DISPATCHER_EEPROM_OFFSET_OFFSET..)
        .and_then(|rest| rest.first_chunk())
        .ok_or(SIZE_PART)?;
    let offset = u32::from_be_bytes(*offset);
    let sent = body.get(DISPATCHER_EEPROM_DATA_OFFSET).copied();
    if !row.permits_offset(offset) {
        return Ok(EepromReply {
            status: row.refused_status,
            value: sent.ok_or(SIZE_PART)?,
            write: None,
        });
    }
    let byte = eeprom_byte(offset).ok_or(Missing {
        part: EEPROM_OFFSET_PART,
        authority: None,
        eeprom_offset: Some(offset),
    })?;
    match row.kind {
        EepromAccess::Read => Ok(EepromReply {
            status: row.status,
            value: written.get(offset).unwrap_or(byte.value),
            write: None,
        }),
        EepromAccess::Write if !byte.plain_write => {
            Err(Unserved::Unmodelled(EEPROM_SECOND_EFFECT_REFUSAL))
        }
        EepromAccess::Write => {
            let value = sent.ok_or(SIZE_PART)?;
            Ok(EepromReply {
                status: row.status,
                value,
                write: Some(EepromWrite { offset, value }),
            })
        }
    }
}

#[cfg(test)]
#[path = "tests/eeprom_hash_tests.rs"]
mod hash_tests;
