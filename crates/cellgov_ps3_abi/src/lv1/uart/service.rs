//! The two lv1 services that hold the peers of the GameOS kernel's
//! service ports: the dispatcher manager (port 10) and the system
//! manager (port 2), with their request headers and their replies.

/// An lv1 service that holds the peer of a port of the GameOS partition's
/// virtual UART.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualUartService {
    /// The system manager, `sysmgr_ss.fself` of lv1's process archive.
    SystemManager,
    /// The dispatcher manager of `ss_server3.fself` of lv1's process
    /// archive.
    DispatcherManager,
}

/// A port of the GameOS partition's virtual UART that an lv1 service
/// constructs at one firmware.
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

/// The service ports for each firmware whose lv1 image shows them, by
/// ascending port number.
///
/// Each service gives process system call 0x10084 the port and the buffer
/// size:
/// - the 4.93 system manager, port 2 and 2048 bytes
///   [OFW-4.93 lv1 a:0x44CF04-0x44CF0C] [OFW-4.93 lv1 a:0x44CF24];
/// - the 4.93 dispatcher manager, the port that the secure loader code
///   gives it and 4096 bytes [OFW-4.93 lv1 a:0x5BF1F8-0x5BF1FC]. That port
///   is 10 [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
///
/// Each port's receive buffer holds no byte at the GameOS kernel's first
/// read.
///
/// # The service ports
///
/// lv1 carries a process archive [OFW-4.93 lv1 a:0x400000-0x4000E4]. Two of
/// its files hold the peer of a port of the GameOS partition:
///
/// - `sysmgr_ss.fself`, lv1's system manager, holds port 2. Its entry is
///   the second [OFW-4.93 lv1 a:0x400014-0x40001C].
/// - `ss_server3.fself` holds port 10 for its dispatcher manager. Its
///   entry is the eighth [OFW-4.93 lv1 a:0x40005C-0x400064].
///
/// Each service writes its port to reply to the partition's request, or on
/// an event that CellGov does not model. So each port's receive buffer is
/// empty at the partition's first read. `GAME_OS_SERVICE_PORTS` holds the
/// two ports. [`SYSTEM_MANAGER_HEADER_BYTES`] and [`DISPATCHER_HEADER_BYTES`]
/// give the evidence for each service.
///
///
/// # The kernel's reads
///
/// At the 4.93 kernel's first read of a service port, the port's receive
/// buffer is empty, and the port has a peer with a reference. The capture
/// `VIRTUAL_UART_PORT_CAPTURE` gives each service port a transmit buffer
/// size other than 0 at the kernel's open. That value is 0 when the port
/// has no such peer; see `VIRTUAL_UART_PARAM_TX_BUFFER_SIZE`. So lv1's
/// read function returns 0 bytes, and the handler returns r3 = 0 and
/// r4 = 0.
///
/// The kernel reads each port through one function, which sends
/// hypercall 162 with the port from its port record
/// [OFW-4.93 lv2_kernel a:0x8000000000016b6c-0x8000000000016b7c]. Its
/// system manager loop opens port 2
/// [OFW-4.93 lv2_kernel a:0x8000000000264388], and reads a 16-byte message
/// header [OFW-4.93 lv2_kernel a:0x8000000000264bb0-0x8000000000264bc0].
/// CellGov's boot of the kernel makes its first read on port 10 before
/// its first `write_virtual_uart`. When lv1 reads 0 bytes, the kernel adds
/// the value 2 to the port's interrupt mask with hypercall 164, and waits
/// for the port's interrupt
/// [OFW-4.93 lv2_kernel a:0x8000000000016b9c-0x8000000000016be0]
/// [OFW-4.93 lv2_kernel a:0x8000000000016aa8-0x8000000000016ac8].
pub const GAME_OS_SERVICE_PORTS: &[GameOsServicePort] = &[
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
/// when no lv1 image read shows a service that holds its peer.
pub fn game_os_service_port(firmware: &str, port: u64) -> Option<&'static GameOsServicePort> {
    GAME_OS_SERVICE_PORTS
        .iter()
        .find(|row| row.firmware == firmware && row.port == port)
}

/// The bytes of the header of a request that the dispatcher manager reads
/// from its port first [OFW-4.93 lv1 a:0x5BD8B8-0x5BD8BC].
///
/// # The dispatcher manager
///
/// The secure loader code of `ss_server3.fself` asks the dispatcher
/// manager for the partition's service port, port 10
/// [OFW-4.93 lv1 a:0x5B7E44-0x5B7E80]. The dispatcher manager constructs
/// the port with a buffer of 4096 bytes, through process system call
/// 0x10084 [OFW-4.93 lv1 a:0x5BF1F0-0x5BF1FC] [OFW-4.93 lv1 a:0x5CA8FC-0x5CA90C].
///
/// The dispatcher manager relays requests and replies. Its receive loop
/// calls one of two functions for a socket that has data
/// [OFW-4.93 lv1 a:0x5BE5D4] [OFW-4.93 lv1 a:0x5BE5E8]:
///
/// - The port function reads the partition's packet and sends it to a
///   socket that it connects to the packet's service
///   [OFW-4.93 lv1 a:0x5BD888] [OFW-4.93 lv1 a:0x5BDC88]. In other cases,
///   it replies to the port with a return value alone
///   [OFW-4.93 lv1 a:0x5BD980] [OFW-4.93 lv1 a:0x5BDAFC].
/// - The service function reads a service's reply from such a socket, and
///   writes it to the port [OFW-4.93 lv1 a:0x5BD3F0]
///   [OFW-4.93 lv1 a:0x5BD524] [OFW-4.93 lv1 a:0x5BD540].
///
/// The service function's send function has no other caller. Two other
/// socket write functions have no direct caller: tables of function
/// descriptors hold them [OFW-4.93 lv1 a:0x5D356C]
/// [OFW-4.93 lv1 a:0x5D3674]. The image read does not show which objects
/// call them. Each write to the port that the image read shows is a reply
/// to a request. So the evidence supports this reading: the dispatcher
/// manager writes nothing to port 10 before the partition sends a request.
///
/// # The dispatcher manager's requests
///
/// The port function [OFW-4.93 lv1 a:0x5BD888] reads a request in this
/// order:
///
/// 1. It reads a header of `DISPATCHER_HEADER_BYTES` bytes from the port
///    [OFW-4.93 lv1 a:0x5BD8B4-0x5BD8E4]. The read function calls the
///    loop [OFW-4.93 lv1 a:0x5BF300-0x5BF318] that reads until it holds
///    each byte that it asks for [OFW-4.93 lv1 a:0x5BEFE0-0x5BF058].
/// 2. It looks up the service id that the header gives; see
///    `dispatcher_header_service`.
/// 3. It reads or discards the request bytes that the header counts, and
///    only then replies; see `dispatcher_header_request_bytes`.
///
/// Step 3 has three paths:
///
/// - For a service id that the lookup does not find, it discards the
///   bytes [OFW-4.93 lv1 a:0x5BD930-0x5BD93C]. It then replies with a
///   return value alone [OFW-4.93 lv1 a:0x5BD980].
/// - When it cannot get a buffer for the larger of the two sizes in the
///   header, it discards the bytes [OFW-4.93 lv1 a:0x5BD994-0x5BD9D0]. It
///   then replies with a return value alone [OFW-4.93 lv1 a:0x5BDAFC].
/// - Otherwise it reads the bytes [OFW-4.93 lv1 a:0x5BDA18-0x5BDA28], and
///   sends them to a socket that it connects to the service.
///
/// The discard function reads pieces of at most 64 bytes until it holds
/// each byte [OFW-4.93 lv1 a:0x5BD6A4-0x5BD71C]. So the dispatcher manager
/// writes nothing to port 10 until the partition sends the header and each
/// request byte that it counts. The reply then comes from the service, or
/// has a return value that depends on the dispatcher manager's own state
/// [OFW-4.93 lv1 a:0x5BD948-0x5BD97C]. [`GAME_OS_DISPATCHER_REPLIES`] gives
/// the first reply to the kernel's first request that CellGov holds.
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
/// [OFW-4.93 lv2_kernel a:0x8000000000229958]. In CellGov's boot, the
/// request bytes that the kernel sends start with this id, as a
/// big-endian doubleword.
///
/// # The kernel's first request
///
/// The kernel writes each port through one function, which sends
/// hypercall 163 with the port from its port record
/// [OFW-4.93 lv2_kernel a:0x8000000000016fc8-0x8000000000016fd8]. In
/// CellGov's boot, the kernel's first two calls write port 10: a header,
/// then the request bytes that it counts. The request object of the
/// kernel holds the request id and the service id; see
/// `GAME_OS_FIRST_DISPATCHER_REQUEST`.
///
/// The kernel's dispatcher client sends a request in this form:
///
/// - The client's constructor sets the client's request count to 0 and
///   its port to 10 [OFW-4.93 lv2_kernel a:0x8000000000212408]
///   [OFW-4.93 lv2_kernel a:0x8000000000212428]
///   [OFW-4.93 lv2_kernel a:0x8000000000212440].
/// - The send function gives the low word of the service id, the request
///   size and the reply size to the header function
///   [OFW-4.93 lv2_kernel a:0x80000000002131b0-0x8000000000213208]. For
///   the class of the first request, both sizes are 0x38
///   [OFW-4.93 lv2_kernel a:0x8000000000229c34].
/// - The header function puts the request count in the word at +0, then
///   increments the count. It puts the service id, the request size and
///   the reply size in the words at +4, +8 and +12
///   [OFW-4.93 lv2_kernel a:0x80000000002121f4-0x80000000002121fc]
///   [OFW-4.93 lv2_kernel a:0x800000000021221c-0x8000000000212230].
/// - It writes the 16 header bytes, then the request bytes
///   [OFW-4.93 lv2_kernel a:0x8000000000212284-0x80000000002122ac].
/// - The request bytes start with the request id and the service id, as
///   big-endian doublewords
///   [OFW-4.93 lv2_kernel a:0x8000000000212e10-0x8000000000212eac].
///
/// So the client's first request has a header with tag 0, service
/// 0x19000, 0x38 request bytes and 0x38 reply bytes.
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
/// [`DISPATCHER_REPLY_CAPTURE`] gives its status and data bytes. The data
/// bytes are the value of the reference console's class. No image read
/// gives them.
///
/// # The reply to the kernel's first request
///
/// The dispatcher manager's map gives service 0x19000 the socket address
/// 0x24 [OFW-4.93 lv1 a:0x5D7100-0x5D710C]. The builder of the map reads
/// that table [OFW-4.93 lv1 a:0x5BECDC-0x5BED50]. `ss_server2.fself` binds
/// a socket to that address and listens on it
/// [OFW-4.93 lv1 a:0x56C484-0x56C4A0] [OFW-4.93 lv1 a:0x58CF48-0x58CFBC].
///
/// `ss_server2` answers a request on one buffer, in this order:
///
/// 1. The request class reads the request bytes from the buffer
///    [OFW-4.93 lv1 a:0x58DF7C-0x58DFB4].
/// 2. The class runs its handler [OFW-4.93 lv1 a:0x58DFB8-0x58DFD4].
/// 3. The class writes its reply fields to the same buffer
///    [OFW-4.93 lv1 a:0x58E044-0x58E07C].
///
/// For request 0x19002, the handler stores its worker's return value as
/// the status [OFW-4.93 lv1 a:0x56CC5C-0x56CC6C]. The worker builds the
/// 16 data bytes with the isolated SPU module `aim_spu_module.self`
/// [OFW-4.93 lv1 a:0x593850] [OFW-4.93 lv1 a:0x56E5C8-0x56E5E4]. The
/// module reads data of the console that another request gives
/// [OFW-4.93 lv1 a:0x56E454-0x56E46C]. So no image read gives the data
/// bytes.
///
/// The class writes two fields of the reply:
///
/// - the status word, at `DISPATCHER_REPLY_STATUS_OFFSET`
///   [OFW-4.93 lv1 a:0x58D67C-0x58D6A8];
/// - the 16 data bytes, at `DISPATCHER_REPLY_DATA_OFFSET`
///   [OFW-4.93 lv1 a:0x56D234-0x56D248].
///
/// Each other byte of the reply is the request byte at the same offset.
///
/// The dispatcher manager keeps the tag and the reply size of the
/// request's header [OFW-4.93 lv1 a:0x5BDC08-0x5BDC18]
/// [OFW-4.93 lv1 a:0x5BC98C-0x5BC9A8]. When the service replies, it
/// writes a header to the port, and then the reply bytes that the header
/// counts [OFW-4.93 lv1 a:0x5BD4FC-0x5BD540]; see
/// `dispatcher_reply_header`.
///
/// The kernel reads these fields of the reply:
///
/// - The request id at +0. The base unmarshal refuses a reply with
///   another id [OFW-4.93 lv2_kernel a:0x8000000000212d18-0x8000000000212d40].
/// - The status word at +16, which it keeps at +24 of the request object
///   [OFW-4.93 lv2_kernel a:0x8000000000212d44-0x8000000000212d6c].
/// - The 16 data bytes at +40
///   [OFW-4.93 lv2_kernel a:0x8000000000229ab0-0x8000000000229b38].
///
/// The kernel keeps the status and the data bytes in a cache object. The
/// capture `DISPATCHER_REPLY_CAPTURE` reads that object on the console;
/// see `GAME_OS_DISPATCHER_REPLIES`.
pub const GAME_OS_DISPATCHER_REPLIES: &[GameOsDispatcherReply] = &[GameOsDispatcherReply {
    firmware: "4.93",
    service: GAME_OS_FIRST_DISPATCHER_SERVICE,
    request: GAME_OS_FIRST_DISPATCHER_REQUEST,
    bytes: 0x38,
    status: 0,
    data: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x84],
}];

/// The reply to request `request` of service `service` at the firmware
/// version `firmware`, or `None` when no source gives it.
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
/// # The kernel's request for random bytes
///
/// In CellGov's boot, the kernel's second request to the dispatcher
/// manager is request 0x5003 of service 0x5000; see
/// `GAME_OS_RANDOM_DISPATCHER_REQUESTS`. The kernel uses its reply in
/// this way:
///
/// - The request object's constructor puts the request id at +8 and the
///   service id at +16
///   [OFW-4.93 lv2_kernel a:0x8000000000227fa4-0x8000000000227fdc].
/// - The class unmarshal copies the 24 reply bytes at +40 to the caller's
///   buffer [OFW-4.93 lv2_kernel a:0x8000000000227fe0-0x80000000002280dc].
/// - The caller keeps the first 20 bytes as the seed of the kernel's
///   random number generator
///   [OFW-4.93 lv2_kernel a:0x8000000000228424-0x800000000022858c]
///   [OFW-4.93 lv2_kernel a:0x8000000000228600-0x8000000000228718]
///   [OFW-4.93 lv2_kernel a:0x8000000000228788-0x80000000002287d0].
///
/// The dispatcher manager's map gives service 0x5000 the socket address
/// 0x23 [OFW-4.93 lv1 a:0x5D70D0-0x5D70DC]. A process of lv1 binds a
/// socket to that address [OFW-4.93 lv1 a:0x4EA9AC-0x4EA9C8]. Its class
/// for request 0x5003 [OFW-4.93 lv1 a:0x506C10-0x506C3C] answers in this
/// order:
///
/// 1. The class keeps the address of the 24 bytes at +40 of the request
///    buffer [OFW-4.93 lv1 a:0x5076A4-0x5076E8] [OFW-4.93 lv1 a:0x5279C4].
/// 2. The handler stores its worker's return value as the status
///    [OFW-4.93 lv1 a:0x508D60-0x508D84].
/// 3. The worker writes the 24 bytes at that address
///    [OFW-4.93 lv1 a:0x50B490-0x50B550].
///
/// The worker gets the bytes from one of two sources:
///
/// - A generator that it seeds from the time base, when process system
///   call 0x100C1 gives 1 for the keys `ss`, `fw`, `dummy` and `rnd`
///   [OFW-4.93 lv1 a:0x50BB98-0x50BC44] [OFW-4.93 lv1 a:0x529864-0x5298A0]
///   [OFW-4.93 lv1 a:0x50B4BC-0x50B50C].
/// - Otherwise, the isolated SPU module `sb_iso_spu_module.self`
///   [OFW-4.93 lv1 a:0x51D674-0x51D718] [OFW-4.93 lv1 a:0x51DAD0-0x51DAE8]
///   [OFW-4.93 lv1 a:0x53F6F8-0x53F70C]. The function that takes the 24
///   bytes from the module's result logs as `sbm_get_rnd`
///   [OFW-4.93 lv1 a:0x51DA00-0x51DA84] [OFW-4.93 lv1 a:0x53F6A8-0x53F6F4].
///
/// So no image read gives the 24 bytes.
///
/// The status 0 is the path that gives the kernel its seed:
///
/// - The worker writes the 24 bytes only on a path where it returns 0
///   [OFW-4.93 lv1 a:0x50B51C] [OFW-4.93 lv1 a:0x50B534-0x50B558].
/// - The kernel's request function returns the status word that it keeps
///   [OFW-4.93 lv2_kernel a:0x80000000002283b8-0x80000000002283ec].
/// - The caller keeps the seed only when that status is 0
///   [OFW-4.93 lv2_kernel a:0x8000000000228470-0x800000000022847c].
pub const GAME_OS_RANDOM_DISPATCHER_REQUESTS: &[GameOsRandomDispatcherRequest] =
    &[GameOsRandomDispatcherRequest {
        firmware: "4.93",
        service: 0x5000,
        request: 0x5003,
        bytes: 0x40,
        status: 0,
    }];

/// The request `request` of service `service` at the firmware version
/// `firmware`, or `None` when no image read shows its reply data to be
/// random.
pub fn game_os_random_dispatcher_request(
    firmware: &str,
    service: u32,
    request: u64,
) -> Option<&'static GameOsRandomDispatcherRequest> {
    GAME_OS_RANDOM_DISPATCHER_REQUESTS
        .iter()
        .find(|row| row.firmware == firmware && row.service == service && row.request == request)
}

/// The bytes of identity data in the reply to a request of
/// [`GAME_OS_IDENTITY_DISPATCHER_REQUESTS`], at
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
/// [OFW-4.93 lv2_kernel a:0x800000000022a140-0x800000000022a154]. Its
/// checks of the data of request 0x19002 compare data bytes 8 to 15, as
/// one big-endian doubleword, with the same two codes
/// [OFW-4.93 lv2_kernel a:0x8000000000229fb0-0x800000000022a008]
/// [OFW-4.93 lv2_kernel a:0x800000000022a024-0x800000000022a07c]. One
/// other kernel function compares this halfword with 0x85, 0x87, 0x89
/// and 0x8C
/// [OFW-4.93 lv2_kernel a:0x80000000000a1df4-0x80000000000a1e14].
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
    /// The count of request bytes and the count of reply bytes that the
    /// request header gives.
    pub bytes: u32,
    /// The status word at [`DISPATCHER_REPLY_STATUS_OFFSET`] of a reply in
    /// which lv1 writes the identity data bytes.
    pub status: u32,
}

/// Each request whose reply data an lv1 image read shows to come from
/// data of the console.
///
/// At 4.93, the kernel's class for request 0x19004 puts the request id at
/// +8 and the service id 0x19000 at +16
/// [OFW-4.93 lv2_kernel a:0x800000000022989c-0x80000000002298ac]. Its
/// size function gives 0x30 as both counts
/// [OFW-4.93 lv2_kernel a:0x8000000000229f34].
///
/// The lv1 handler stores its worker's return value as the status
/// [OFW-4.93 lv1 a:0x56D328-0x56D338]. The worker returns 0 only when
/// each of its three steps returns 0
/// [OFW-4.93 lv1 a:0x56D688-0x56D6E8] [OFW-4.93 lv1 a:0x56D70C]. Its
/// last step returns 0 only when it copies the 8 data bytes
/// [OFW-4.93 lv1 a:0x56D964-0x56D99C] [OFW-4.93 lv1 a:0x56DD50-0x56DD84].
///
/// An isolated SPU module of lv1 derives the data bytes from data of the
/// console, so no image read gives them.
///
/// # The kernel's identity request
///
/// The kernel's request 0x19004 of service 0x19000 gets reply data that
/// no image read gives; see `GAME_OS_IDENTITY_DISPATCHER_REQUESTS`. The
/// kernel's marshal for the request writes the 8 bytes at +50 of the
/// object to +40 of the request bytes
/// [OFW-4.93 lv2_kernel a:0x8000000000229ecc-0x8000000000229f14].
///
/// `ss_server2` answers the request in this order:
///
/// 1. Its class for request 0x19004 keeps an 8-byte field at +50
///    [OFW-4.93 lv1 a:0x56CA14-0x56CA3C].
/// 2. The server calls slot 9 of the class's table, which holds the
///    handler [OFW-4.93 lv1 a:0x58DFC4] [OFW-4.93 lv1 a:0x5986E4]
///    [OFW-4.93 lv1 a:0x59CCE8].
/// 3. The handler gives the field to its worker and stores the worker's
///    return value as the status [OFW-4.93 lv1 a:0x56D314-0x56D338].
/// 4. The worker runs function 3 of the isolated SPU module that builds
///    the data of request 0x19002 [OFW-4.93 lv1 a:0x56DC18-0x56DC2C]
///    [OFW-4.93 lv1 a:0x56E1A4] [OFW-4.93 lv1 a:0x56E230-0x56E240]
///    [OFW-4.93 lv1 a:0x56DAF0].
///
/// So no image read gives the data bytes. The module derives them from
/// data of the console.
pub const GAME_OS_IDENTITY_DISPATCHER_REQUESTS: &[GameOsIdentityDispatcherRequest] =
    &[GameOsIdentityDispatcherRequest {
        firmware: "4.93",
        service: 0x19000,
        request: 0x19004,
        bytes: 0x30,
        status: 0,
    }];

/// The request `request` of service `service` at the firmware version
/// `firmware`, or `None` when no image read shows its reply data to come
/// from data of the console.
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
/// # The system manager
///
/// The system manager's boot function for a partition does these steps in
/// this order:
///
/// 1. It calls the port function [OFW-4.93 lv1 a:0x44E990]. That function
///    constructs port 2 of the partition's virtual UART with a buffer of
///    2048 bytes, through process system call 0x10084
///    [OFW-4.93 lv1 a:0x44CF04-0x44CF24] [OFW-4.93 lv1 a:0x464BC8-0x464BD8].
///    It then opens the port's peer as a file, keeps the descriptor, and
///    gives the descriptor a receive function
///    [OFW-4.93 lv1 a:0x44CF58-0x44CF9C].
/// 2. It activates the partition's logical PU [OFW-4.93 lv1 a:0x44E9B8].
/// 3. It tells two other services that the boot is done
///    [OFW-4.93 lv1 a:0x44E9E8] [OFW-4.93 lv1 a:0x44B26C-0x44B2AC]. That
///    step does not use the descriptor.
///
/// The system manager writes the port only through the descriptor. Four
/// functions of its image read the descriptor:
///
/// - The send function writes a 16-byte header and a payload
///   [OFW-4.93 lv1 a:0x44C4C4] [OFW-4.93 lv1 a:0x44C544-0x44C558].
/// - The receive function reads a header and a payload. It then calls the
///   request handler of the header's service id through a table
///   [OFW-4.93 lv1 a:0x44CD54] [OFW-4.93 lv1 a:0x44CD80-0x44CE44]
///   [OFW-4.93 lv1 a:0x46FD60-0x46FF4C].
/// - One request handler writes more bytes after its reply
///   [OFW-4.93 lv1 a:0x44DF70-0x44DF7C] [OFW-4.93 lv1 a:0x44DFEC-0x44DFF8].
/// - The teardown function closes the descriptor and destructs the port
///   [OFW-4.93 lv1 a:0x44CE60-0x44CEC8].
///
/// Each call of the send function sends one of these messages:
///
/// - a reply, from a request handler that the receive function calls;
/// - a command, service id 3, when the system manager stops the partition
///   [OFW-4.93 lv1 a:0x44CC10-0x44CC1C] [OFW-4.93 lv1 a:0x44F54C];
/// - an external event, service id 4, of a power or thermal event
///   [OFW-4.93 lv1 a:0x44CC80-0x44CC8C] [OFW-4.93 lv1 a:0x452FE8-0x452FFC].
///
/// Linux `drivers/ps3/ps3-sys-manager.c` gives the same direction for each
/// of these service ids, in `enum ps3_sys_manager_service_id`. It gives the
/// codes 3, 4, 7 and 8 of the events in `enum ps3_sys_manager_event`.
///
/// So the system manager writes nothing to port 2 before the partition
/// sends a request, unless a shutdown or an external event comes first.
/// CellGov models neither. The system manager keeps the peer's descriptor
/// open until the teardown.
///
/// # The system manager's requests
///
/// The image `sysmgr_ss.fself` is fake-signed, and its two segments are
/// plaintext in lv1's image. Its SCE header gives a header size of 0x480
/// [OFW-4.93 lv1 a:0x4218C0-0x4218D4]. Its ELF program headers place the
/// segments at these addresses [OFW-4.93 lv1 a:0x421990-0x4219FC]:
///
/// - the code, at vaddr 0x80000000, at a:0x431D40;
/// - the data, at vaddr 0xC0000000, at a:0x471D40, with 0xCE88 bytes in the
///   file of 0xDD58 bytes in memory.
///
/// The entry descriptor gives the TOC 0xC0012F40
/// [OFW-4.93 lv1 a:0x472FF0-0x472FFC].
///
/// The receive function [OFW-4.93 lv1 a:0x44CD54] does these steps in
/// this order:
///
/// 1. It fills a header with the version 1, the size 16 and 0 in each
///    other field [OFW-4.93 lv1 a:0x44CD60-0x44CD7C]
///    [OFW-4.93 lv1 a:0x44BA78-0x44BAA8].
/// 2. It reads `SYSTEM_MANAGER_HEADER_BYTES` bytes over the header with
///    one read, process system call 9
///    [OFW-4.93 lv1 a:0x44CD80-0x44CD94] [OFW-4.93 lv1 a:0x468DB0-0x468DBC].
///    A read that returns another count ends the function with no handler
///    [OFW-4.93 lv1 a:0x44CDB0-0x44CDB4].
/// 3. It reads the payload bytes that
///    `system_manager_payload_read` gives, in a loop of reads
///    [OFW-4.93 lv1 a:0x44CDDC-0x44CE10].
/// 4. It calls the request handler of `system_manager_handler_index`
///    through the table [OFW-4.93 lv1 a:0x44CE14-0x44CE44]. The handler
///    gets the payload and the tag; see `system_manager_header_tag`.
///
/// The table at TOC slot r2 - 29520 holds vaddr 0x8003E020, which is
/// a:0x46FD60 [OFW-4.93 lv1 a:0x47D930-0x47D934]. So no handler runs, and
/// no reply comes, until the partition sends the header and the payload
/// bytes that the receive function reads.
///
/// The 4.93 kernel's function [OFW-4.93 lv2_kernel a:0x80000000002646d8]
/// sends a request of service id 9 with 8 payload bytes in one write of
/// 24 bytes [OFW-4.93 lv2_kernel a:0x80000000002646e0-0x800000000026471c].
/// It stores 1 in payload byte 0 and its r4 in payload byte 1. It stores
/// no other payload byte. In CellGov's boot, this request is the kernel's
/// first write to port 2, and its r4 is 2; see
/// `GAME_OS_FIRST_SYSTEM_MANAGER_SERVICE`.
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
/// [OFW-4.93 lv2_kernel a:0x800000000026470c]. Entry 9 of the receive
/// function's table holds its handler; see
/// [`GAME_OS_SYSTEM_MANAGER_REPLIES`].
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
/// is 0, so the header counts 16. The capture
/// [`SYSTEM_MANAGER_REPLY_CAPTURE`] gives bytes 1, 2 and 4 to 15.
///
/// The handler replies to payload byte 1 = 1 with service id 0x0A, its
/// tag and 8 payload bytes [OFW-4.93 lv1 a:0x44DF2C-0x44DF60]. It then
/// writes the bytes that the system manager keeps, which count 0 at
/// CellGov's boot.
///
/// # The system manager's replies
///
/// Entry 9 of the table [OFW-4.93 lv1 a:0x46FDA8-0x46FDAC] holds the
/// descriptor of the handler [OFW-4.93 lv1 a:0x44DE84]
/// [OFW-4.93 lv1 a:0x477760-0x47776C]. The handler reads payload byte 1
/// [OFW-4.93 lv1 a:0x44DEA0-0x44DEC4]. For the value 2, it replies with
/// service id 0x0B and 16 payload bytes
/// [OFW-4.93 lv1 a:0x44DF0C-0x44DF24]. The function
/// [OFW-4.93 lv1 a:0x44BAF4-0x44BB14] builds these payload bytes:
///
/// - byte 0 is 2;
/// - bytes 1 and 2 are bytes 2 and 3 at vaddr 0xC000D35B
///   [OFW-4.93 lv1 a:0x45242C-0x452440] [OFW-4.93 lv1 a:0x47E1B8-0x47E1BC];
/// - byte 3 is 0;
/// - bytes 4 to 7 are the word at vaddr 0xC000D2D8
///   [OFW-4.93 lv1 a:0x44DEF4] [OFW-4.93 lv1 a:0x44DF08]
///   [OFW-4.93 lv1 a:0x47DA48-0x47DA4C];
/// - bytes 8 to 15 are the doubleword at +96 of the current partition's
///   state object, or 0 with no such object
///   [OFW-4.93 lv1 a:0x44DEE0-0x44DEF0] [OFW-4.93 lv1 a:0x44F780-0x44F7A0].
///
/// Both vaddrs are past the 0xCE88 file bytes of the data segment. So the
/// system manager sets them while it runs, and no image read gives their
/// values. The 4.93 kernel keeps the reply's fields in its system manager
/// object, and the console capture `SYSTEM_MANAGER_REPLY_CAPTURE` of that
/// object gives bytes 1, 2 and 4 to 15; see `GAME_OS_SYSTEM_MANAGER_REPLIES`.
/// The image read gives where each of them comes from:
///
/// - The system controller setup stores the word at 0xC000D2D8
///   [OFW-4.93 lv1 a:0x453DE4-0x453DF8]. The word is bytes 4 to 7 of a
///   reply of the system controller on `/dev/sc1`
///   [OFW-4.93 lv1 a:0x4547E8-0x454810] [OFW-4.93 lv1 a:0x453C38-0x453C4C].
/// - The partition's constructor sets +96 to 7 when a byte of system
///   manager state is 0 [OFW-4.93 lv1 a:0x4501BC-0x4501FC].
/// - Bytes 1 and 2 hold the byte at +24 of that object and a byte of
///   system manager state [OFW-4.93 lv1 a:0x44F3D0-0x44F3DC]. The
///   constructor sets +24 to 1 [OFW-4.93 lv1 a:0x4501D4].
///
/// For payload byte 1 = 1, the handler replies with service id 0x0A and 8
/// payload bytes. It then writes the bytes that the system manager keeps
/// for the partition [OFW-4.93 lv1 a:0x44DF2C-0x44DFC8]. The payload
/// holds these fields:
///
/// - byte 0 is the request's payload byte 1 [OFW-4.93 lv1 a:0x44DF58];
/// - byte 1 is 0 [OFW-4.93 lv1 a:0x44DF38];
/// - bytes 2 and 3 are the low halfword of the count at vaddr
///   0xC000D1A0 [OFW-4.93 lv1 a:0x44DF44] [OFW-4.93 lv1 a:0x44DF54];
/// - bytes 4 to 7 are 0 [OFW-4.93 lv1 a:0x44DF5C].
///
/// The handler's r7 is the count. It then writes the count's bytes from the buffer
/// whose address is at vaddr 0xC000D1A8 [OFW-4.93 lv1 a:0x44DF64-0x44DFC8].
/// The init stores the address of a 1536-byte buffer there
/// [OFW-4.93 lv1 a:0x44CFC0-0x44CFF8]. The TOC slots r2 - 29456 and
/// r2 - 29464 hold these vaddrs [OFW-4.93 lv1 a:0x47D968-0x47D974].
///
/// CellGov's boot is the first GameOS boot after lv1 starts, and the
/// count is 0 at that boot:
///
/// - The init calls the system controller setup and then stores the count
///   [OFW-4.93 lv1 a:0x44B164-0x44B170]. The setup clears the 256 bytes
///   of the block at vaddr 0xC000D35B. It fills them only when bit 0 of
///   the word at vaddr 0xC000D2D8 is set
///   [OFW-4.93 lv1 a:0x453E40-0x453E64]. The capture gives that word as
///   4, so byte 5 of the block is 0.
/// - The init sets the count to byte 5; see
///   `SYSTEM_MANAGER_INIT_STORED_MAX`.
/// - Only the handler of a request of service id 0x0A sets another count
///   [OFW-4.93 lv1 a:0x44D448-0x44D470]. The kernel sends that request
///   from `sys_sm_shutdown` [OFW-4.93 lv2_kernel a:0x800000000000aae8].
///   No row answers it, so no request in CellGov's boot sets the count.
/// - The reply takes each byte that it writes from the count
///   [OFW-4.93 lv1 a:0x44DFA4-0x44DFAC], so a later reply also counts 0.
///
/// The capture gives the count that the console's kernel kept as 1536.
/// That count is above the init's largest, so it came from a
/// `sys_sm_shutdown` call of an earlier GameOS boot.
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
