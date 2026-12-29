//! The bytes that the dispatcher manager writes to its port for a
//! complete request: a reply header, then the service's reply bytes.
//!
//! The dispatcher manager writes the partition's id over the doubleword at
//! [`DISPATCHER_PARTITION_ID_OFFSET`] of the request, and no service of
//! the tables below writes that doubleword. The service writes its reply
//! fields over the request bytes. So each other byte of the reply is the
//! request byte at the same offset. CellGov builds the reply only for a
//! request of one of these tables:
//! - [`cellgov_ps3_abi::lv1::uart::GAME_OS_DISPATCHER_REPLIES`], with the
//!   status and the data bytes of its row;
//! - [`cellgov_ps3_abi::lv1::uart::GAME_OS_RANDOM_DISPATCHER_REQUESTS`],
//!   with the status of its row and [`SYNTHETIC_RANDOM_DATA`];
//! - [`cellgov_ps3_abi::lv1::uart::GAME_OS_IDENTITY_DISPATCHER_REQUESTS`],
//!   with the status of its row and the data bytes of a console identity;
//! - [`cellgov_ps3_abi::lv1::uart::GAME_OS_EEPROM_DISPATCHER_REQUESTS`],
//!   with the status of its row and the EEPROM byte that [`eeprom_reply`]
//!   gives.
//!
//! Each row holds for the authority ids that it permits. lv1 checks the
//! request's authority id before a service gets the request
//! [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18]. A request with another id gets a
//! refusal that names the id, because a policy file that was not read can
//! permit more ids.
//!
//! Facts: `topic:lv1.uart.reply_to_the_kernel_s_first_request`,
//! `topic:lv1.uart.kernel_s_eeprom_request`,
//! `topic:lv1.uart.reply_partition_id`,
//! `topic:lv1.uart.request_authority_ids`.

use cellgov_ps3_abi::lv1::uart::{
    dispatcher_header_reply_bytes, dispatcher_header_request_bytes, dispatcher_header_service,
    dispatcher_header_tag, dispatcher_reply_header, game_os_dispatcher_reply,
    game_os_eeprom_dispatcher_request, game_os_identity_dispatcher_request,
    game_os_random_dispatcher_request, DispatcherAccess, DISPATCHER_AUTHORITY_OFFSET,
    DISPATCHER_EEPROM_DATA_OFFSET, DISPATCHER_HEADER_BYTES, DISPATCHER_PARTITION_ID_OFFSET,
    DISPATCHER_RANDOM_DATA_BYTES, DISPATCHER_REPLY_DATA_OFFSET, DISPATCHER_REPLY_STATUS_OFFSET,
    GAME_OS_DISPATCHER_PARTITION_ID, GAME_OS_FIRST_DISPATCHER_REQUEST,
    GAME_OS_FIRST_DISPATCHER_SERVICE,
};

use super::eeprom::{eeprom_reply, EepromWrite, WrittenBytes};
use super::request::{PendingRequest, REQUEST_PREFIX_BYTES};
use super::write::refuse;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::identity::ConsoleIdentity;
use crate::request::HypercallRequest;

const HEADER: usize = DISPATCHER_HEADER_BYTES as usize;

/// The part of the reply to a request of service 0x19000 that no source
/// gives, for a request id that no source gives a reply of.
pub(super) const SERVICE_REQUEST_PART: &str =
    "a reply of this request, which a service of lv1 gives";

/// The part of the reply to a request of a service that no source gives
/// a reply of.
pub(super) const REQUEST_PART: &str = "a reply of this service, which the dispatcher manager \
                                       relays from the service or gives from its own state";

/// The part of the reply to request 0x19002 under a console identity
/// whose product code is not the device type that a source gives.
pub(super) const DEVICE_TYPE_PART: &str =
    "a device type for the product code of the served console identity";

/// The part of the reply to a request whose table row does not permit its
/// authority id.
pub(super) const AUTHORITY_PART: &str = "the status of the reply for the request's authority id";

/// The part of the reply to a request whose sizes are not the sizes of
/// the reply that a source gives.
pub(super) const SIZE_PART: &str = "a reply with these request and reply sizes";

/// The random data bytes that CellGov gives in each reply to a request of
/// [`cellgov_ps3_abi::lv1::uart::GAME_OS_RANDOM_DISPATCHER_REQUESTS`].
///
/// CellGov serves random bytes that lv1 draws as one committed synthetic
/// value, so a run reproduces on every machine.
pub(super) const SYNTHETIC_RANDOM_DATA: [u8; DISPATCHER_RANDOM_DATA_BYTES] =
    *b"CellGov synthetic random";

/// The fields of a reply that a table row gives.
struct ServedReply {
    /// The count of request bytes and the count of reply bytes.
    bytes: u32,
    /// The status word at [`DISPATCHER_REPLY_STATUS_OFFSET`].
    status: u32,
    /// The offset of `data` in the reply bytes.
    data_offset: usize,
    data: Vec<u8>,
    /// The EEPROM byte that the request writes.
    eeprom: Option<EepromWrite>,
}

/// The part of a reply that no source gives.
pub(super) struct Missing {
    pub(super) part: &'static str,
    /// The request's authority id, when `part` depends on it.
    pub(super) authority: Option<u64>,
    /// The request's EEPROM offset, when `part` depends on it.
    pub(super) eeprom_offset: Option<u32>,
}

impl From<&'static str> for Missing {
    fn from(part: &'static str) -> Self {
        Self {
            part,
            authority: None,
            eeprom_offset: None,
        }
    }
}

/// Why a request of the tables gets no reply.
pub(super) enum Unserved {
    /// No source gives a part of the reply.
    Missing(Missing),
    /// A source gives what lv1 does for the request, and CellGov does not
    /// model it. The text is the refusal's.
    Unmodelled(&'static str),
}

impl From<Missing> for Unserved {
    fn from(missing: Missing) -> Self {
        Self::Missing(missing)
    }
}

impl From<&'static str> for Unserved {
    fn from(part: &'static str) -> Self {
        Self::Missing(part.into())
    }
}

/// Checks that `access` permits the authority id of the request bytes
/// `body`.
///
/// # Errors
///
/// Returns the [`Missing`] part in these cases:
/// - `body` ends before the end of the authority id;
/// - `access` does not permit the id.
fn check_authority(body: &[u8], access: DispatcherAccess) -> Result<(), Missing> {
    let bytes = body
        .get(DISPATCHER_AUTHORITY_OFFSET..)
        .and_then(|rest| rest.first_chunk())
        .ok_or(SIZE_PART)?;
    let sent = u64::from_be_bytes(*bytes);
    if access.permits(sent) {
        Ok(())
    } else {
        Err(Missing {
            part: AUTHORITY_PART,
            authority: Some(sent),
            eeprom_offset: None,
        })
    }
}

/// The state that a reply depends on.
#[derive(Clone, Copy)]
pub(super) struct ReplyState<'a> {
    /// The console identity whose data bytes a reply of the identity table
    /// holds.
    pub(super) identity: &'a ConsoleIdentity,
    /// The EEPROM bytes that the partition wrote.
    pub(super) eeprom: &'a WrittenBytes,
}

/// The reply that CellGov builds for request `request` of service
/// `service` at `firmware`, after `state`.
///
/// `body` holds the request bytes after the request header.
///
/// # Errors
///
/// Returns the [`Missing`] part in these cases:
/// - no table gives the request;
/// - `body` ends before the end of its authority id, or the row does not
///   permit that id;
/// - the request is 0x19002, and the product code of the console identity
///   is not the device type of the reply's row.
///
/// Returns the [`Unserved`] of [`eeprom_reply`] when the request is of the
/// EEPROM table and that function gives no reply.
fn served_reply(
    firmware: &str,
    state: ReplyState<'_>,
    service: u32,
    request: u64,
    body: &[u8],
) -> Result<ServedReply, Unserved> {
    if let Some(random) = game_os_random_dispatcher_request(firmware, service, request) {
        check_authority(body, random.access)?;
        return Ok(ServedReply {
            bytes: random.bytes,
            status: random.status,
            data_offset: DISPATCHER_REPLY_DATA_OFFSET,
            data: SYNTHETIC_RANDOM_DATA.to_vec(),
            eeprom: None,
        });
    }
    if let Some(row) = game_os_identity_dispatcher_request(firmware, service, request) {
        check_authority(body, row.access)?;
        return Ok(ServedReply {
            bytes: row.bytes,
            status: row.status,
            data_offset: DISPATCHER_REPLY_DATA_OFFSET,
            data: state.identity.reply_data(row.data),
            eeprom: None,
        });
    }
    if let Some(row) = game_os_eeprom_dispatcher_request(firmware, service, request) {
        // lv1 makes its access check before the service reads the offset
        // [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18].
        check_authority(body, row.access)?;
        let reply = eeprom_reply(row, state.eeprom, body)?;
        return Ok(ServedReply {
            bytes: row.bytes,
            status: row.status,
            data_offset: DISPATCHER_EEPROM_DATA_OFFSET,
            data: vec![reply.value],
            eeprom: reply.write,
        });
    }
    let reply = game_os_dispatcher_reply(firmware, service, request)
        .ok_or_else(|| unserved_part(service))?;
    check_authority(body, reply.access)?;
    let first =
        service == GAME_OS_FIRST_DISPATCHER_SERVICE && request == GAME_OS_FIRST_DISPATCHER_REQUEST;
    if first && !state.identity.has_device_type(&reply.data) {
        return Err(DEVICE_TYPE_PART.into());
    }
    Ok(ServedReply {
        bytes: reply.bytes,
        status: reply.status,
        data_offset: DISPATCHER_REPLY_DATA_OFFSET,
        data: reply.data.to_vec(),
        eeprom: None,
    })
}

/// The part of the reply that no source gives, for a request of service
/// `service` that no table serves.
fn unserved_part(service: u32) -> &'static str {
    if service == GAME_OS_FIRST_DISPATCHER_SERVICE {
        SERVICE_REQUEST_PART
    } else {
        REQUEST_PART
    }
}

/// The refusal of a complete request whose bytes the hypervisor did not
/// keep.
pub(super) const UNKEPT_REFUSAL: &str =
    "the reply to a complete request on the dispatcher manager's port whose bytes past the first \
     24 the partition sent in more than one write";

/// The refusal of a write whose bytes complete a request and are more
/// than its bytes.
pub(super) const OVERRUN_REFUSAL: &str =
    "a virtual UART write whose bytes complete a request on the dispatcher manager's port and \
     start a second request";

/// The refusal of a reply to bytes that do not complete a request.
const INCOMPLETE_REFUSAL: &str =
    "the reply to a request on the dispatcher manager's port that the partition did not complete";

/// Why CellGov builds no reply for a complete request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoReply {
    /// The partition sent the request's bytes past the first 24 in more
    /// than one write, so the hypervisor did not keep each request byte
    /// that the reply echoes.
    Unkept,
    /// The bytes do not complete the request.
    Incomplete,
    /// The last write holds bytes past the end of the request.
    Overrun,
    /// No source gives a part of the reply to the complete request.
    Unsourced(Unsourced),
    /// CellGov does not model what lv1 does for the complete request. The
    /// text is the refusal's.
    Unmodelled(&'static str),
}

/// A complete request, and the part of its reply that no source gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unsourced {
    /// The service id that the request header gives.
    pub(super) service: u32,
    /// The request id that the request bytes start with, or `None` when
    /// the header counts fewer than 8 request bytes.
    pub(super) request: Option<u64>,
    /// The request's authority id, when `part` depends on it.
    pub(super) authority: Option<u64>,
    /// The request's EEPROM offset, when `part` depends on it.
    pub(super) eeprom_offset: Option<u32>,
    /// The part of the reply that no source gives.
    pub(super) part: &'static str,
}

impl NoReply {
    /// The refusal of the write `request` that sent the request's last
    /// bytes.
    pub(super) fn refusal(self, request: &HypercallRequest) -> HypercallDisposition {
        let what = match self {
            Self::Unkept => UNKEPT_REFUSAL,
            Self::Incomplete => INCOMPLETE_REFUSAL,
            Self::Overrun => OVERRUN_REFUSAL,
            Self::Unmodelled(what) => what,
            Self::Unsourced(unsourced) => {
                return HypercallDisposition::Refused(HypercallRefusal::DispatcherRequest {
                    unit: request.unit,
                    pc: request.pc,
                    service: unsourced.service,
                    request: unsourced.request,
                    authority: unsourced.authority,
                    eeprom_offset: unsourced.eeprom_offset,
                    part: unsourced.part,
                })
            }
        };
        refuse(request, what)
    }
}

/// The bytes of the reply of [`dispatcher_reply_with`] with the console
/// identity [`SYNTHETIC_CONSOLE_IDENTITY`](crate::SYNTHETIC_CONSOLE_IDENTITY)
/// and no written EEPROM byte.
///
/// # Errors
///
/// Returns the [`NoReply`] of [`dispatcher_reply_with`].
#[cfg(test)]
pub(super) fn dispatcher_reply(
    firmware: &str,
    pending: &PendingRequest,
    last: &[u8],
) -> Result<Vec<u8>, NoReply> {
    let identity = &crate::identity::SYNTHETIC_CONSOLE_IDENTITY;
    dispatcher_reply_of(firmware, identity, pending, last)
}

/// The bytes of the reply of [`dispatcher_reply_with`] with the console
/// identity `identity` and no written EEPROM byte.
///
/// # Errors
///
/// Returns the [`NoReply`] of [`dispatcher_reply_with`].
#[cfg(test)]
fn dispatcher_reply_of(
    firmware: &str,
    identity: &ConsoleIdentity,
    pending: &PendingRequest,
    last: &[u8],
) -> Result<Vec<u8>, NoReply> {
    let eeprom = &WrittenBytes::default();
    let state = ReplyState { identity, eeprom };
    dispatcher_reply_with(firmware, state, pending, last).map(|reply| reply.bytes)
}

/// What the dispatcher manager does for a complete request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DispatcherReply {
    /// The bytes that it writes to its port.
    pub(super) bytes: Vec<u8>,
    /// The EEPROM byte that the request writes.
    pub(super) eeprom: Option<EepromWrite>,
}

/// The reply of the dispatcher manager when the partition's write of
/// `last` completes `pending`, after `state`.
///
/// # Errors
///
/// Returns the [`NoReply`] in these cases:
/// - `pending` holds more bytes than the hypervisor keeps, so CellGov
///   does not hold each request byte that the reply echoes;
/// - `pending` and `last` do not complete the request;
/// - `last` holds bytes past the end of the request;
/// - no table that CellGov builds a reply from gives the header's service
///   and the request id at `firmware`;
/// - the request's table row does not permit its authority id;
/// - the request is for an EEPROM byte, and [`eeprom_reply`] gives no
///   reply;
/// - the request is 0x19002, and the product code of the console identity
///   is not the device type that its table row gives;
/// - the header's counts are not the counts of that reply.
pub(super) fn dispatcher_reply_with(
    firmware: &str,
    state: ReplyState<'_>,
    pending: &PendingRequest,
    last: &[u8],
) -> Result<DispatcherReply, NoReply> {
    let Some(kept) = usize::try_from(pending.sent)
        .ok()
        .filter(|&sent| sent <= REQUEST_PREFIX_BYTES)
    else {
        return Err(NoReply::Unkept);
    };
    let bytes = [&pending.prefix[..kept], last].concat();
    let Some(header) = bytes
        .get(..HEADER)
        .and_then(|header| <[u8; HEADER]>::try_from(header).ok())
    else {
        return Err(NoReply::Incomplete);
    };
    let request_bytes = dispatcher_header_request_bytes(&header) as usize;
    match bytes.len().cmp(&(HEADER + request_bytes)) {
        std::cmp::Ordering::Less => return Err(NoReply::Incomplete),
        std::cmp::Ordering::Greater => return Err(NoReply::Overrun),
        std::cmp::Ordering::Equal => {}
    }
    let service = dispatcher_header_service(&header);
    let id = pending.with(last).first_doubleword();
    let missing = |missing: Missing| {
        NoReply::Unsourced(Unsourced {
            service,
            request: id,
            authority: missing.authority,
            eeprom_offset: missing.eeprom_offset,
            part: missing.part,
        })
    };
    let unsourced = |part: &'static str| missing(part.into());
    let reply_bytes = dispatcher_header_reply_bytes(&header);
    let id_known = id.ok_or_else(|| unsourced(unserved_part(service)))?;
    let mut body = bytes[HEADER..].to_vec();
    let served = served_reply(firmware, state, service, id_known, &body);
    let reply = served.map_err(|unserved| match unserved {
        Unserved::Missing(part) => missing(part),
        Unserved::Unmodelled(what) => NoReply::Unmodelled(what),
    })?;
    if request_bytes != reply.bytes as usize || reply_bytes != reply.bytes {
        return Err(unsourced(SIZE_PART));
    }
    let partition = DISPATCHER_PARTITION_ID_OFFSET..DISPATCHER_PARTITION_ID_OFFSET + 8;
    let status = DISPATCHER_REPLY_STATUS_OFFSET..DISPATCHER_REPLY_STATUS_OFFSET + 4;
    let data = reply.data_offset..reply.data_offset + reply.data.len();
    body.get_mut(partition)
        .ok_or_else(|| unsourced(SIZE_PART))?
        .copy_from_slice(&GAME_OS_DISPATCHER_PARTITION_ID.to_be_bytes());
    body.get_mut(status)
        .ok_or_else(|| unsourced(SIZE_PART))?
        .copy_from_slice(&reply.status.to_be_bytes());
    body.get_mut(data)
        .ok_or_else(|| unsourced(SIZE_PART))?
        .copy_from_slice(&reply.data);
    let tag = dispatcher_header_tag(&header);
    Ok(DispatcherReply {
        bytes: [&dispatcher_reply_header(tag, reply_bytes)[..], &body].concat(),
        eeprom: reply.eeprom,
    })
}

#[cfg(test)]
#[path = "tests/reply_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/reply_unsourced_tests.rs"]
mod unsourced_tests;

#[cfg(test)]
#[path = "tests/reply_authority_tests.rs"]
mod authority_tests;

#[cfg(test)]
#[path = "tests/reply_random_tests.rs"]
mod random_tests;

#[cfg(test)]
#[path = "tests/reply_eeprom_tests.rs"]
mod eeprom_tests;

#[cfg(test)]
#[path = "tests/reply_identity_tests.rs"]
mod identity_tests;

#[cfg(test)]
#[path = "tests/reply_identity_served_tests.rs"]
mod identity_served_tests;
