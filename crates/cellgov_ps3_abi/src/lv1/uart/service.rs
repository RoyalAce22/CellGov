//! The lv1 services that hold the peers of the GameOS partition's service
//! ports. This module also has the request headers and the replies of the
//! dispatcher manager (port 10) and the system manager (port 2). See
//! [`GAME_OS_AV_COMMANDS`](super::GAME_OS_AV_COMMANDS) for the AV manager
//! (port 0).

use super::{DispatcherAccess, DEVICE_ID_ACCESS_RULES, RANDOM_ACCESS_RULES};

/// An lv1 service that holds the peer of a port of the GameOS partition's
/// virtual UART.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualUartService {
    /// The AV manager, a part of the system manager's program.
    AvManager,
    /// The system manager, `sysmgr_ss.fself` of lv1's process archive.
    SystemManager,
    /// The dispatcher manager of `ss_server3.fself` of lv1's process
    /// archive.
    DispatcherManager,
}

/// A port of the GameOS partition's virtual UART that one of these
/// services constructs at one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsServicePort {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The port number.
    pub port: u64,
    /// The service that holds the port's peer.
    pub service: VirtualUartService,
    /// The bytes of the buffer that the service gives the port.
    pub buffer_bytes: u64,
}

/// The port of each service for each firmware whose lv1 image shows it, by
/// ascending port number.
///
/// Each service gives process system call 0x10084 the port and the buffer
/// size:
/// - the 4.93 AV manager, port 0 [OFW-4.93 lv1 a:0x4393B8-0x4393D4] and
///   2048 bytes [OFW-4.93 lv1 a:0x438F8C-0x438F98];
/// - the 4.93 system manager, port 2 and 2048 bytes
///   [OFW-4.93 lv1 a:0x44CF04-0x44CF0C] [OFW-4.93 lv1 a:0x44CF24];
/// - the 4.93 dispatcher manager, the port that the secure loader code
///   gives it and 4096 bytes [OFW-4.93 lv1 a:0x5BF1F8-0x5BF1FC]. That port
///   is 10 [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
///
/// Each service writes its port only to reply to the partition's request,
/// or on an event that CellGov does not model; see
/// [`SYSTEM_MANAGER_HEADER_BYTES`] and [`DISPATCHER_HEADER_BYTES`]. The AV
/// manager writes its events 7 to 9 even when the partition enables no event
/// [OFW-4.93 lv1 a:0x439EC4-0x439F14] [OFW-4.93 lv1 a:0x43A288]
/// [OFW-4.93 lv1 a:0x449494-0x449504]. It writes them, as each other event,
/// only for a record that it read from the HDMI controller
/// [OFW-4.93 lv1 a:0x439CC0-0x439CF4] [OFW-4.93 lv1 a:0x43A34C-0x43A36C].
/// CellGov declares a controller that reports no event, because its display
/// is connected before the partition starts and does not change. So
/// each port's receive buffer is empty at the kernel's first read. The
/// port has a peer with a reference, and that read gets r3 = 0 and r4 = 0.
///
/// Facts: `topic:lv1.uart.service_ports`, `topic:lv1.uart.kernel_s_reads_of_a_service_port`,
/// `lv1.uart.av_manager.event_source`, `lv1.uart.av_manager.ungated_events`,
/// `hw.audio_output.output_start.av_port_number`,
/// `hw.audio_output.output_start.av_port_buffer`.
pub const GAME_OS_SERVICE_PORTS: &[GameOsServicePort] = &[
    GameOsServicePort {
        firmware: "4.93",
        port: 0,
        service: VirtualUartService::AvManager,
        buffer_bytes: 0x800,
    },
    GameOsServicePort {
        firmware: "4.93",
        port: 2,
        service: VirtualUartService::SystemManager,
        buffer_bytes: 0x800,
    },
    GameOsServicePort {
        firmware: "4.93",
        port: 10,
        service: VirtualUartService::DispatcherManager,
        buffer_bytes: 0x1000,
    },
];

/// The service port `port` at the firmware version `firmware`, or `None`
/// when [`GAME_OS_SERVICE_PORTS`] has no such row.
pub fn game_os_service_port(firmware: &str, port: u64) -> Option<&'static GameOsServicePort> {
    GAME_OS_SERVICE_PORTS
        .iter()
        .find(|row| row.firmware == firmware && row.port == port)
}

/// The bytes of the header of a request that the dispatcher manager reads
/// from its port first [OFW-4.93 lv1 a:0x5BD8B8-0x5BD8BC].
///
/// Each write to port 10 that an image read shows is a reply to a
/// request. The dispatcher manager writes nothing to port 10 until the
/// partition sends the header and each request byte that it counts. The
/// reply then comes from the service, or is a return value alone that
/// depends on the dispatcher manager's own state.
///
/// Facts: `topic:lv1.uart.dispatcher_manager`, `topic:lv1.uart.dispatcher_manager_s_requests`.
pub const DISPATCHER_HEADER_BYTES: u64 = 16;

/// The service id that the request header `header` gives: its big-endian
/// word at +4.
///
/// The port function looks up that word [OFW-4.93 lv1 a:0x5BD910-0x5BD920].
pub const fn dispatcher_header_service(header: &[u8; DISPATCHER_HEADER_BYTES as usize]) -> u32 {
    u32::from_be_bytes([header[4], header[5], header[6], header[7]])
}

/// The count of request bytes after the request header `header`: its
/// big-endian word at +8.
///
/// The port function gives that word to the discard function
/// [OFW-4.93 lv1 a:0x5BD934-0x5BD93C], and to the read of the request
/// bytes [OFW-4.93 lv1 a:0x5BDA18-0x5BDA28].
pub const fn dispatcher_header_request_bytes(
    header: &[u8; DISPATCHER_HEADER_BYTES as usize],
) -> u32 {
    u32::from_be_bytes([header[8], header[9], header[10], header[11]])
}

/// The service id of the 4.93 GameOS kernel's first request to the
/// dispatcher manager.
///
/// The constructor of the kernel's request object stores it at +16
/// [OFW-4.93 lv2_kernel a:0x8000000000229950]
/// [OFW-4.93 lv2_kernel a:0x800000000022995c].
pub const GAME_OS_FIRST_DISPATCHER_SERVICE: u32 = 0x19000;

/// The request id of the 4.93 GameOS kernel's first request to the
/// dispatcher manager.
///
/// The constructor of the kernel's request object stores it at +8
/// [OFW-4.93 lv2_kernel a:0x800000000022994c]
/// [OFW-4.93 lv2_kernel a:0x8000000000229958].
///
/// In CellGov's boot, the kernel's first two writes to port 10 send this
/// request. Its header has the tag 0, the service 0x19000, 0x38 request
/// bytes and 0x38 reply bytes. Its request bytes start with this id, as a
/// big-endian doubleword.
///
/// Facts: `topic:lv1.uart.kernel_s_first_dispatcher_request`.
pub const GAME_OS_FIRST_DISPATCHER_REQUEST: u64 = 0x19002;

/// The tag of the request header `header`: its big-endian word at +0.
///
/// The port function keeps the tag for the reply
/// [OFW-4.93 lv1 a:0x5BDC0C] [OFW-4.93 lv1 a:0x5BC9A4].
pub const fn dispatcher_header_tag(header: &[u8; DISPATCHER_HEADER_BYTES as usize]) -> u32 {
    u32::from_be_bytes([header[0], header[1], header[2], header[3]])
}

/// The count of reply bytes that the request header `header` gives: its
/// big-endian word at +12.
///
/// The port function keeps the count for the reply
/// [OFW-4.93 lv1 a:0x5BDC08] [OFW-4.93 lv1 a:0x5BC990].
pub const fn dispatcher_header_reply_bytes(header: &[u8; DISPATCHER_HEADER_BYTES as usize]) -> u32 {
    u32::from_be_bytes([header[12], header[13], header[14], header[15]])
}

/// The header that the dispatcher manager writes to its port before a
/// service's reply to a request with the tag `tag` and `reply_bytes`
/// reply bytes.
///
/// The service function puts the tag in the word at +0, 0 in the words at
/// +4 and +8, and the count in the word at +12
/// [OFW-4.93 lv1 a:0x5BD4FC-0x5BD520]. It takes that path only when its
/// receive call returns 0 in r31 [OFW-4.93 lv1 a:0x5BD464-0x5BD474].
pub const fn dispatcher_reply_header(
    tag: u32,
    reply_bytes: u32,
) -> [u8; DISPATCHER_HEADER_BYTES as usize] {
    let t = tag.to_be_bytes();
    let n = reply_bytes.to_be_bytes();
    [
        t[0], t[1], t[2], t[3], 0, 0, 0, 0, 0, 0, 0, 0, n[0], n[1], n[2], n[3],
    ]
}

/// The offset of the 4-byte status word in the reply bytes of a request
/// that `ss_server2.fself` answers [OFW-4.93 lv1 a:0x58D684-0x58D6A8].
pub const DISPATCHER_REPLY_STATUS_OFFSET: usize = 16;

/// The offset of the 16 data bytes in the reply bytes of request 0x19002
/// [OFW-4.93 lv1 a:0x58D59C] [OFW-4.93 lv1 a:0x56D234-0x56D248].
pub const DISPATCHER_REPLY_DATA_OFFSET: usize = 40;

/// The bytes of the data field of the reply to request 0x19002
/// [OFW-4.93 lv1 a:0x56D244].
pub const DISPATCHER_REPLY_DATA_BYTES: usize = 16;

/// The offset in the data bytes of the reply to request 0x19002 of the
/// big-endian doubleword that the kernel compares with the product codes
/// [OFW-4.93 lv2_kernel a:0x8000000000229fb0-0x800000000022a008]
/// [OFW-4.93 lv2_kernel a:0x800000000022a024-0x800000000022a07c].
///
/// The data bytes end with this doubleword.
pub const DISPATCHER_DEVICE_TYPE_OFFSET: usize = 8;

/// The console capture of the reply that the 4.93 kernel kept from its
/// first dispatcher manager request.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const DISPATCHER_REPLY_CAPTURE: &str = "lv2_aim_device_type";

/// The reply of a service of lv1 to one request of the GameOS kernel, at
/// one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsDispatcherReply {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The service id that the request header gives.
    pub service: u32,
    /// The request id that the request bytes start with.
    pub request: u64,
    /// The authority ids that lv1's access check permits.
    pub access: DispatcherAccess,
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at [`DISPATCHER_REPLY_STATUS_OFFSET`].
    pub status: u32,
    /// The data bytes at [`DISPATCHER_REPLY_DATA_OFFSET`].
    pub data: [u8; DISPATCHER_REPLY_DATA_BYTES],
}

/// Each reply that a source gives.
///
/// The 4.93 kernel's first request has 0x38 request bytes and 0x38 reply
/// bytes; see [`GAME_OS_FIRST_DISPATCHER_REQUEST`]. The capture
/// [`DISPATCHER_REPLY_CAPTURE`] gives its status and data bytes. An
/// isolated SPU module builds the data bytes from data of the console, so
/// no image read gives them.
///
/// lv1's access class for the request, 0x43
/// [OFW-4.93 lv1 a:0x5D7830-0x5D783C], has a default rule that permits
/// each authority id [OFW-4.93 lv1 a:0x5C5D00-0x5C5D0C].
///
/// `ss_server2.fself` writes the status and the data bytes over the
/// request bytes that the dispatcher manager sends on. Each other byte of
/// the reply is the byte sent on at the same offset; see
/// [`DISPATCHER_PARTITION_ID_OFFSET`](super::DISPATCHER_PARTITION_ID_OFFSET).
///
/// Facts: `topic:lv1.uart.reply_to_the_kernel_s_first_request`,
/// `topic:lv1.uart.request_authority_ids`.
pub const GAME_OS_DISPATCHER_REPLIES: &[GameOsDispatcherReply] = &[GameOsDispatcherReply {
    firmware: "4.93",
    service: GAME_OS_FIRST_DISPATCHER_SERVICE,
    request: GAME_OS_FIRST_DISPATCHER_REQUEST,
    access: DispatcherAccess::EachId,
    bytes: 0x38,
    status: 0,
    data: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x84],
}];

/// The reply to request `request` of service `service` at the firmware
/// version `firmware`, or `None` when no source gives it.
///
/// The reply holds only for an authority id that the row's `access`
/// permits.
pub fn game_os_dispatcher_reply(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsDispatcherReply> {
    GAME_OS_DISPATCHER_REPLIES
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}

/// The bytes of random data in the reply to a request of
/// [`GAME_OS_RANDOM_DISPATCHER_REQUESTS`], at
/// [`DISPATCHER_REPLY_DATA_OFFSET`]
/// [OFW-4.93 lv2_kernel a:0x8000000000227fe0-0x80000000002280dc]
/// [OFW-4.93 lv1 a:0x50B54C].
pub const DISPATCHER_RANDOM_DATA_BYTES: usize = 24;

/// A request of the GameOS kernel whose reply holds random bytes that lv1
/// draws, at one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsRandomDispatcherRequest {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The service id that the request header gives.
    pub service: u32,
    /// The request id that the request bytes start with.
    pub request: u64,
    /// The authority ids that lv1's access check permits.
    pub access: DispatcherAccess,
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at [`DISPATCHER_REPLY_STATUS_OFFSET`] of a reply in
    /// which lv1 writes the random data bytes.
    pub status: u32,
}

/// Each request whose reply data an lv1 image read shows to be random.
///
/// The 4.93 kernel's class gives 0x40 as both counts
/// [OFW-4.93 lv2_kernel a:0x8000000000228178]. It sets the request id
/// 0x5003 and the service id 0x5000
/// [OFW-4.93 lv2_kernel a:0x8000000000227fb0-0x8000000000227fc0]. The
/// lv1 worker returns 0 when it writes the random data bytes, and the
/// handler stores that value as the status
/// [OFW-4.93 lv1 a:0x50B534-0x50B558] [OFW-4.93 lv1 a:0x508D7C-0x508D84].
///
/// lv1 draws the 24 bytes from a generator or an isolated SPU module, so
/// no image read gives them.
///
/// Facts: `topic:lv1.uart.kernel_s_request_for_random_bytes`,
/// `topic:lv1.uart.request_authority_ids`.
pub const GAME_OS_RANDOM_DISPATCHER_REQUESTS: &[GameOsRandomDispatcherRequest] =
    &[GameOsRandomDispatcherRequest {
        firmware: "4.93",
        service: 0x5000,
        request: 0x5003,
        access: DispatcherAccess::Rules(RANDOM_ACCESS_RULES),
        bytes: 0x40,
        status: 0,
    }];

/// The request `request` of service `service` at the firmware version
/// `firmware`, or `None` when no image read shows its reply data to be
/// random.
///
/// The status holds only for an authority id that the row's `access`
/// permits.
pub fn game_os_random_dispatcher_request(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsRandomDispatcherRequest> {
    GAME_OS_RANDOM_DISPATCHER_REQUESTS
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}

/// The bytes of [`GameOsIdentityData::ProductCodes`] in a reply, at
/// [`DISPATCHER_REPLY_DATA_OFFSET`].
///
/// The 4.93 kernel's unmarshal copies the 8 reply bytes at +40 to its
/// request object
/// [OFW-4.93 lv2_kernel a:0x8000000000229e30-0x8000000000229e78]. The lv1
/// worker copies the first 8 bytes of the module's result to its field
/// [OFW-4.93 lv1 a:0x56D964-0x56D970] [OFW-4.93 lv1 a:0x56DD6C-0x56DD78].
pub const DISPATCHER_IDENTITY_DATA_BYTES: usize = 8;

/// The offset in the identity data bytes of the product code, a
/// big-endian halfword.
///
/// The kernel's checks compare this halfword with 0x81 and 0x82
/// [OFW-4.93 lv2_kernel a:0x800000000022a10c-0x800000000022a118]
/// [OFW-4.93 lv2_kernel a:0x800000000022a140-0x800000000022a154].
///
/// Facts: `topic:lv1.uart.kernel_s_identity_request`.
pub const IDENTITY_DATA_PRODUCT_CODE_OFFSET: usize = 2;

/// The offset in the identity data bytes of the product sub code, a
/// big-endian halfword.
///
/// The kernel compares this halfword with these values:
/// - 9, when the product code is 0x81
///   [OFW-4.93 lv2_kernel a:0x800000000022a120-0x800000000022a134];
/// - 0x8F and 0x90, when the product code is 0x82
///   [OFW-4.93 lv2_kernel a:0x800000000022a160-0x800000000022a170];
/// - the range 1 to 12
///   [OFW-4.93 lv2_kernel a:0x8000000000058a7c-0x8000000000058a88];
/// - an unsigned bound of at most 0x12, then 0x8F and 0x90
///   [OFW-4.93 lv2_kernel a:0x80000000000a1e7c-0x80000000000a1e94].
pub const IDENTITY_DATA_PRODUCT_SUB_CODE_OFFSET: usize = 4;

/// The bytes of [`GameOsIdentityData::DeviceId`] in a reply, at
/// [`DISPATCHER_REPLY_DATA_OFFSET`].
///
/// The 4.93 kernel's unmarshal copies the 16 reply bytes at +40 to its
/// request object
/// [OFW-4.93 lv2_kernel a:0x8000000000229780-0x8000000000229808]. The lv1
/// class writes its 16-byte field there [OFW-4.93 lv1 a:0x56D084-0x56D098].
///
/// Facts: `topic:lv1.uart.kernel_s_device_id_request`.
pub const DISPATCHER_DEVICE_ID_BYTES: usize = 16;

/// The console capture of the first word of the device ID bytes that the
/// kernel keeps from its own request 0x19003.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const DEVICE_ID_REPLY_CAPTURE: &str = "lv2_device_id_kept";

/// The data of the console that a reply to a request of
/// [`GAME_OS_IDENTITY_DISPATCHER_REQUESTS`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOsIdentityData {
    /// The product code and the product sub code, in
    /// [`DISPATCHER_IDENTITY_DATA_BYTES`] bytes.
    ProductCodes,
    /// The console's device ID, in [`DISPATCHER_DEVICE_ID_BYTES`] bytes.
    DeviceId,
}

/// A request of the GameOS kernel whose reply data an isolated SPU module
/// of lv1 derives from data of the console, at one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsIdentityDispatcherRequest {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The service id that the request header gives.
    pub service: u32,
    /// The request id that the request bytes start with.
    pub request: u64,
    /// The authority ids that lv1's access check permits.
    pub access: DispatcherAccess,
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at [`DISPATCHER_REPLY_STATUS_OFFSET`] of a reply in
    /// which lv1 writes the identity data bytes.
    pub status: u32,
    /// The data at [`DISPATCHER_REPLY_DATA_OFFSET`].
    pub data: GameOsIdentityData,
}

/// Each request whose reply data an lv1 image read shows to come from
/// data of the console.
///
/// At 4.93, the kernel's class for each request puts the request id at +8
/// and the service id 0x19000 at +16. Its size function gives both counts:
/// - request 0x19003 [OFW-4.93 lv2_kernel a:0x80000000002298ec-0x80000000002298fc],
///   with 0x38 as both counts [OFW-4.93 lv2_kernel a:0x8000000000229a74];
/// - request 0x19004 [OFW-4.93 lv2_kernel a:0x800000000022989c-0x80000000002298ac],
///   with 0x30 as both counts [OFW-4.93 lv2_kernel a:0x8000000000229f34].
///
/// The lv1 handler of each request stores its worker's return value as
/// the status [OFW-4.93 lv1 a:0x56D364-0x56D374]
/// [OFW-4.93 lv1 a:0x56D328-0x56D338]. The worker returns 0 only when it
/// copies the data bytes.
///
/// An isolated SPU module of lv1 derives the data bytes from data of the
/// console, so no image read gives them.
///
/// lv1's access class for request 0x19004, 0x57
/// [OFW-4.93 lv1 a:0x5D7850-0x5D785C], has a default rule that permits
/// each authority id [OFW-4.93 lv1 a:0x5C5D24-0x5C5D30]. Request 0x19003
/// has the rules [`DEVICE_ID_ACCESS_RULES`]. The capture
/// [`DEVICE_ID_REPLY_CAPTURE`] shows status 0 for the kernel's own
/// authority id, which the first of these rules permits.
///
/// Facts: `topic:lv1.uart.kernel_s_device_id_request`,
/// `topic:lv1.uart.kernel_s_identity_request`,
/// `topic:lv1.uart.request_authority_ids`.
pub const GAME_OS_IDENTITY_DISPATCHER_REQUESTS: &[GameOsIdentityDispatcherRequest] = &[
    GameOsIdentityDispatcherRequest {
        firmware: "4.93",
        service: 0x19000,
        request: 0x19003,
        access: DispatcherAccess::Rules(DEVICE_ID_ACCESS_RULES),
        bytes: 0x38,
        status: 0,
        data: GameOsIdentityData::DeviceId,
    },
    GameOsIdentityDispatcherRequest {
        firmware: "4.93",
        service: 0x19000,
        request: 0x19004,
        access: DispatcherAccess::EachId,
        bytes: 0x30,
        status: 0,
        data: GameOsIdentityData::ProductCodes,
    },
];

/// The request `request` of service `service` at the firmware version
/// `firmware`, or `None` when no image read shows its reply data to come
/// from data of the console.
///
/// The status holds only for an authority id that the row's `access`
/// permits.
pub fn game_os_identity_dispatcher_request(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsIdentityDispatcherRequest> {
    GAME_OS_IDENTITY_DISPATCHER_REQUESTS
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}

/// The bytes of the header of a request that the system manager reads
/// from its port first, with one read
/// [OFW-4.93 lv1 a:0x44CD84-0x44CD94].
///
/// The system manager writes port 2 only to reply to a request, to stop
/// the partition, or for an external event. CellGov models neither of the
/// last two. No handler runs, and no reply comes, until the partition
/// sends the header and the payload bytes that the receive function reads.
///
/// Facts: `topic:lv1.uart.system_manager`, `topic:lv1.uart.system_manager_s_requests`.
pub const SYSTEM_MANAGER_HEADER_BYTES: u64 = 16;

/// The count of payload bytes that the system manager's request header
/// `header` gives: its big-endian word at +4.
///
/// The receive function loads that word for the payload read
/// [OFW-4.93 lv1 a:0x44CDB8]. Linux `struct ps3_sys_manager_header` names
/// it `payload_size`.
pub const fn system_manager_header_payload_bytes(
    header: &[u8; SYSTEM_MANAGER_HEADER_BYTES as usize],
) -> u32 {
    u32::from_be_bytes([header[4], header[5], header[6], header[7]])
}

/// The service id that the system manager's request header `header`
/// gives: its big-endian halfword at +8.
///
/// The receive function loads that halfword for its log call
/// [OFW-4.93 lv1 a:0x44CD9C]. Linux `struct ps3_sys_manager_header` names
/// it `service_id`.
pub const fn system_manager_header_service(
    header: &[u8; SYSTEM_MANAGER_HEADER_BYTES as usize],
) -> u16 {
    u16::from_be_bytes([header[8], header[9]])
}

/// The tag of the system manager's request header `header`: its
/// big-endian word at +12.
///
/// The receive function gives that word to the request handler in r4
/// [OFW-4.93 lv1 a:0x44CE30]. Linux `struct ps3_sys_manager_header` names
/// it `request_tag`.
pub const fn system_manager_header_tag(header: &[u8; SYSTEM_MANAGER_HEADER_BYTES as usize]) -> u32 {
    u32::from_be_bytes([header[12], header[13], header[14], header[15]])
}

/// The largest count of payload bytes that the system manager's receive
/// function reads after one header [OFW-4.93 lv1 a:0x44CDBC-0x44CDC4].
pub const SYSTEM_MANAGER_PAYLOAD_MAX: u32 = 2048;

/// The count of payload bytes that the system manager's receive function
/// reads after a header that counts `payload_bytes`.
///
/// The function compares the count as a signed word
/// [OFW-4.93 lv1 a:0x44CDB8-0x44CDD8]. The value is one of these:
/// - `None` for 0: the function ends with no handler and no reply;
/// - 0 for a negative count: the read loop reads no byte, and the handler
///   runs [OFW-4.93 lv1 a:0x44CDFC-0x44CE10];
/// - [`SYSTEM_MANAGER_PAYLOAD_MAX`] for a count above it. The port keeps
///   the other bytes, and the next call reads them as a header;
/// - the count for each other value.
pub const fn system_manager_payload_read(payload_bytes: u32) -> Option<u32> {
    let count = payload_bytes as i32;
    if count == 0 {
        None
    } else if count < 0 {
        Some(0)
    } else if payload_bytes > SYSTEM_MANAGER_PAYLOAD_MAX {
        Some(SYSTEM_MANAGER_PAYLOAD_MAX)
    } else {
        Some(payload_bytes)
    }
}

/// The largest index of the system manager's request handler table. The
/// table holds 62 entries [OFW-4.93 lv1 a:0x46FD60-0x46FF4C].
pub const SYSTEM_MANAGER_HANDLER_INDEX_MAX: u8 = 0x3D;

/// The index that the system manager's receive function takes for a
/// service id whose low byte is above [`SYSTEM_MANAGER_HANDLER_INDEX_MAX`]
/// [OFW-4.93 lv1 a:0x44CE18-0x44CE20].
///
/// Linux names service id 6 `PS3_SM_SERVICE_ID_REQUEST_ERROR`.
pub const SYSTEM_MANAGER_REQUEST_ERROR_INDEX: u8 = 6;

/// The index of the request handler that the system manager's receive
/// function calls for the service id `service`.
///
/// The function loads only the low byte of the service id, header byte 9
/// [OFW-4.93 lv1 a:0x44CE14]. A byte above
/// [`SYSTEM_MANAGER_HANDLER_INDEX_MAX`] becomes
/// [`SYSTEM_MANAGER_REQUEST_ERROR_INDEX`] [OFW-4.93 lv1 a:0x44CE18-0x44CE20].
pub const fn system_manager_handler_index(service: u16) -> u8 {
    let low = service.to_be_bytes()[1];
    if low > SYSTEM_MANAGER_HANDLER_INDEX_MAX {
        SYSTEM_MANAGER_REQUEST_ERROR_INDEX
    } else {
        low
    }
}

/// The service id of the 4.93 GameOS kernel's first request to the
/// system manager in CellGov's boot.
///
/// The kernel's function stores it at +8 of the header
/// [OFW-4.93 lv2_kernel a:0x80000000002646fc]
/// [OFW-4.93 lv2_kernel a:0x800000000026470c]. In CellGov's boot, payload
/// byte 1 of this request is 2; see [`GAME_OS_SYSTEM_MANAGER_REPLIES`].
///
/// Facts: `topic:lv1.uart.system_manager_s_requests`.
pub const GAME_OS_FIRST_SYSTEM_MANAGER_SERVICE: u16 = 9;

/// The header that the system manager writes to its port before a reply
/// of the service id `service`, with `payload_bytes` payload bytes and
/// the tag `tag`.
///
/// The send function gives the header builder the low byte of its service
/// id, its tag, and its payload count plus its r7
/// [OFW-4.93 lv1 a:0x44C4CC-0x44C510]. The builder sets these fields
/// [OFW-4.93 lv1 a:0x44BA78-0x44BAA8]:
/// - the version 1 at +0 and the size 16 at +1;
/// - the count as a word at +4;
/// - the service id as a halfword at +8;
/// - the tag as a word at +12;
/// - 0 in each other byte.
///
/// The send function then writes the header and the payload with one
/// write [OFW-4.93 lv1 a:0x44C514-0x44C558].
pub const fn system_manager_reply_header(
    service: u8,
    payload_bytes: u32,
    tag: u32,
) -> [u8; SYSTEM_MANAGER_HEADER_BYTES as usize] {
    let n = payload_bytes.to_be_bytes();
    let t = tag.to_be_bytes();
    [
        1, 0x10, 0, 0, n[0], n[1], n[2], n[3], 0, service, 0, 0, t[0], t[1], t[2], t[3],
    ]
}

/// The offset of the payload byte that the handler of service id 9
/// branches on [OFW-4.93 lv1 a:0x44DEA0].
pub const SYSTEM_MANAGER_SELECTOR_OFFSET: usize = 1;

/// The console capture of the reply fields that the 4.93 kernel kept from
/// the system manager's replies of service ids 0x0B and 0x0A.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const SYSTEM_MANAGER_REPLY_CAPTURE: &str = "lv2_system_manager_reply";

/// The most bytes that the system manager's init keeps for the reply of
/// service id 0x0A.
///
/// The init sets the count to byte 5 of the block at vaddr 0xC000D35B
/// only when that byte is not above 128 [OFW-4.93 lv1 a:0x44CFE0]
/// [OFW-4.93 lv1 a:0x4527D0-0x452800].
pub const SYSTEM_MANAGER_INIT_STORED_MAX: u64 = 128;

/// The system manager's reply to one request of the GameOS kernel, at one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsSystemManagerReply {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The index of the request handler; see
    /// [`system_manager_handler_index`].
    pub handler: u8,
    /// The payload byte at [`SYSTEM_MANAGER_SELECTOR_OFFSET`].
    pub selector: u8,
    /// The service id of the reply.
    pub reply_service: u8,
    /// The payload bytes of the reply.
    pub payload: &'static [u8],
    /// The bytes that the handler writes after the payload.
    pub trailing: &'static [u8],
}

impl GameOsSystemManagerReply {
    /// The payload count in the reply's header.
    ///
    /// The send function adds its r7 to its payload count
    /// [OFW-4.93 lv1 a:0x44C4CC]. A handler that writes bytes after the
    /// payload gives their count in r7 [OFW-4.93 lv1 a:0x44DF50].
    pub const fn header_count(&self) -> usize {
        self.payload.len() + self.trailing.len()
    }

    /// The bytes that the system manager writes to its port for this reply
    /// to a request with the tag `tag`, or `None` when the header count
    /// does not fit in a word.
    ///
    /// The bytes are the header of [`system_manager_reply_header`], the
    /// payload, and then the trailing bytes. The handler writes the
    /// trailing bytes after the send function returns
    /// [OFW-4.93 lv1 a:0x44DF64-0x44DFC8].
    pub fn written_bytes(&self, tag: u32) -> Option<Vec<u8>> {
        let count = u32::try_from(self.header_count()).ok()?;
        let head = system_manager_reply_header(self.reply_service, count, tag);
        Some([&head[..], self.payload, self.trailing].concat())
    }
}

/// Each system manager reply that a source gives.
///
/// The handler of service id 9 replies to payload byte 1 = 2 with service
/// id 0x0B, its tag and 16 payload bytes
/// [OFW-4.93 lv1 a:0x44DEA8] [OFW-4.93 lv1 a:0x44DF10-0x44DF24]. Its r7
/// is 0, and the header counts 16. The capture
/// [`SYSTEM_MANAGER_REPLY_CAPTURE`] gives bytes 1, 2 and 4 to 15. The
/// system manager sets them while it runs, so no image read gives them.
///
/// The handler replies to payload byte 1 = 1 with service id 0x0A, its
/// tag and 8 payload bytes [OFW-4.93 lv1 a:0x44DF2C-0x44DF60]. It then
/// writes the bytes that the system manager keeps, which count 0 at
/// CellGov's boot. That boot is the first GameOS boot after lv1 starts.
/// The console's count of 1536 comes from a `sys_sm_shutdown` call of an
/// earlier boot.
///
/// Facts: `topic:lv1.uart.system_manager_s_replies`.
pub const GAME_OS_SYSTEM_MANAGER_REPLIES: &[GameOsSystemManagerReply] = &[
    GameOsSystemManagerReply {
        firmware: "4.93",
        handler: 9,
        selector: 2,
        reply_service: 0x0B,
        payload: &[2, 1, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 7],
        trailing: &[],
    },
    GameOsSystemManagerReply {
        firmware: "4.93",
        handler: 9,
        selector: 1,
        reply_service: 0x0A,
        payload: &[1, 0, 0, 0, 0, 0, 0, 0],
        trailing: &[],
    },
];

/// The reply to a request of service id `service` whose payload byte at
/// [`SYSTEM_MANAGER_SELECTOR_OFFSET`] is `selector`, at the firmware
/// version `firmware`, or `None` when no source gives it.
///
/// The receive function selects the handler by
/// [`system_manager_handler_index`].
pub fn game_os_system_manager_reply(
    firmware: &str,
    service: u16,
    selector: u8,
) -> Option<&'static GameOsSystemManagerReply> {
    let handler = system_manager_handler_index(service);
    GAME_OS_SYSTEM_MANAGER_REPLIES
        .iter()
        .find(|row| row.firmware == firmware && row.handler == handler && row.selector == selector)
}

/// A request handler of the system manager that sends no reply, at one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsSilentSystemManagerHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The index of the request handler; see
    /// [`system_manager_handler_index`].
    pub handler: u8,
}

/// Each request handler that an lv1 image read shows to send no reply.
///
/// The handler of service id 8 sets which external events the system
/// manager sends to the partition, from the word at +4 of the payload
/// [OFW-4.93 lv1 a:0x44C3F4-0x44C460]. The partition gets no reply. When
/// the word enables power events, the system manager sends each power
/// event that it kept until then [OFW-4.93 lv1 a:0x453600-0x453668]. It
/// keeps none at a boot with no power button event.
///
/// Linux names service id 8 `PS3_SM_SERVICE_ID_SET_ATTR`.
///
/// Facts: `topic:lv1.uart.system_manager_s_attribute_request`.
pub const GAME_OS_SILENT_SYSTEM_MANAGER_HANDLERS: &[GameOsSilentSystemManagerHandler] =
    &[GameOsSilentSystemManagerHandler {
        firmware: "4.93",
        handler: 8,
    }];

/// Whether an image read of the firmware version `firmware` shows that
/// the system manager sends no reply to a request of service id
/// `service`.
///
/// The receive function selects the handler by
/// [`system_manager_handler_index`].
pub fn system_manager_sends_no_reply(firmware: &str, service: u16) -> bool {
    let handler = system_manager_handler_index(service);
    GAME_OS_SILENT_SYSTEM_MANAGER_HANDLERS
        .iter()
        .any(|row| row.firmware == firmware && row.handler == handler)
}
