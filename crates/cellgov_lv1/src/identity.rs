//! The one synthetic console identity that CellGov serves.
//!
//! On the console, lv1 gives the kernel data that it derives from the
//! console's identity, and each console gives different bytes. CellGov
//! serves one fixed synthetic identity in their place, so a run
//! reproduces on every machine. The identity holds the fields that
//! CellGov's answers give the kernel. No field is the value of one real
//! console.
//!
//! An operator can give the hypervisor another identity with
//! [`Hypervisor::set_console_identity`](crate::Hypervisor::set_console_identity).

use cellgov_ps3_abi::lv1::device_id::{
    DEVICE_ID_COMPANY_OFFSET, DEVICE_ID_COMPANY_SCE, DEVICE_ID_PRODUCT_CODE_OFFSET,
    DEVICE_ID_PRODUCT_SUB_CODE_OFFSET, DEVICE_ID_UNIQUE_BYTES, DEVICE_ID_UNIQUE_OFFSET,
};
use cellgov_ps3_abi::lv1::uart::{
    GameOsIdentityData, DISPATCHER_DEVICE_ID_BYTES, DISPATCHER_DEVICE_TYPE_OFFSET,
    DISPATCHER_IDENTITY_DATA_BYTES, DISPATCHER_REPLY_DATA_BYTES, IDENTITY_DATA_PRODUCT_CODE_OFFSET,
    IDENTITY_DATA_PRODUCT_SUB_CODE_OFFSET,
};

/// The fields of a console identity that CellGov serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleIdentity {
    /// The product code; see [`IDENTITY_DATA_PRODUCT_CODE_OFFSET`].
    pub product_code: u16,
    /// The product sub code; see [`IDENTITY_DATA_PRODUCT_SUB_CODE_OFFSET`].
    pub product_sub_code: u16,
    /// The network device's MAC address, in the low
    /// [`NET_CONTROL_MAC_ADDRESS_BITS`](cellgov_ps3_abi::lv1::network::NET_CONTROL_MAC_ADDRESS_BITS)
    /// bits.
    pub mac_address: u64,
    /// The two wireless channel words that lv1 gets with the MAC address;
    /// see [`net_control_channels`](cellgov_ps3_abi::lv1::network::net_control_channels).
    pub channel_words: [u64; 2],
}

impl Default for ConsoleIdentity {
    /// [`SYNTHETIC_CONSOLE_IDENTITY`].
    fn default() -> Self {
        SYNTHETIC_CONSOLE_IDENTITY
    }
}

impl ConsoleIdentity {
    /// The data bytes of a reply that holds `data`.
    pub(crate) fn reply_data(&self, data: GameOsIdentityData) -> Vec<u8> {
        match data {
            GameOsIdentityData::ProductCodes => self.dispatcher_data().to_vec(),
            GameOsIdentityData::DeviceId => self.device_id().to_vec(),
        }
    }

    /// The device ID: the data bytes of the reply to request 0x19003 of
    /// service 0x19000.
    ///
    /// The ID holds the identity's own codes, as the reply to request
    /// 0x19004 does. The bytes that differ on each console are the ASCII
    /// text `CellGov!` for every identity.
    ///
    /// Facts: `topic:lv1.identity.device_id_layout`,
    /// `topic:lv1.uart.kernel_s_device_id_request`.
    pub const fn device_id(&self) -> [u8; DISPATCHER_DEVICE_ID_BYTES] {
        const _: () =
            assert!(DEVICE_ID_UNIQUE_OFFSET + DEVICE_ID_UNIQUE_BYTES == DISPATCHER_DEVICE_ID_BYTES);
        let mut id = [0; DISPATCHER_DEVICE_ID_BYTES];
        let company = DEVICE_ID_COMPANY_SCE.to_be_bytes();
        let code = self.product_code.to_be_bytes();
        let sub_code = self.product_sub_code.to_be_bytes();
        id[DEVICE_ID_COMPANY_OFFSET] = company[0];
        id[DEVICE_ID_COMPANY_OFFSET + 1] = company[1];
        id[DEVICE_ID_PRODUCT_CODE_OFFSET] = code[0];
        id[DEVICE_ID_PRODUCT_CODE_OFFSET + 1] = code[1];
        id[DEVICE_ID_PRODUCT_SUB_CODE_OFFSET] = sub_code[0];
        id[DEVICE_ID_PRODUCT_SUB_CODE_OFFSET + 1] = sub_code[1];
        let mut at = 0;
        while at < DEVICE_ID_UNIQUE_BYTES {
            id[DEVICE_ID_UNIQUE_OFFSET + at] = SYNTHETIC_DEVICE_ID_UNIQUE[at];
            at += 1;
        }
        id
    }

    /// The data bytes of the reply to request 0x19004 of service 0x19000.
    ///
    /// The two codes are big-endian halfwords at their offsets. No source
    /// gives the format of the halfwords at +0 and +6. CellGov knows of no
    /// kernel test of them, and gives 0 in them.
    pub(crate) const fn dispatcher_data(&self) -> [u8; DISPATCHER_IDENTITY_DATA_BYTES] {
        let mut data = [0; DISPATCHER_IDENTITY_DATA_BYTES];
        let code = self.product_code.to_be_bytes();
        let sub_code = self.product_sub_code.to_be_bytes();
        data[IDENTITY_DATA_PRODUCT_CODE_OFFSET] = code[0];
        data[IDENTITY_DATA_PRODUCT_CODE_OFFSET + 1] = code[1];
        data[IDENTITY_DATA_PRODUCT_SUB_CODE_OFFSET] = sub_code[0];
        data[IDENTITY_DATA_PRODUCT_SUB_CODE_OFFSET + 1] = sub_code[1];
        data
    }

    /// Whether the product code is the device type in `data`, the data
    /// bytes of the reply to request 0x19002.
    ///
    /// The kernel compares the product code and the device type with the
    /// same codes, so a reply whose device type differs tells the kernel
    /// of a second console.
    pub(crate) fn has_device_type(&self, data: &[u8; DISPATCHER_REPLY_DATA_BYTES]) -> bool {
        // The slice below holds 8 bytes only while the doubleword ends the data.
        const _: () = assert!(DISPATCHER_DEVICE_TYPE_OFFSET + 8 == DISPATCHER_REPLY_DATA_BYTES);
        let mut device_type = [0; 8];
        device_type.copy_from_slice(&data[DISPATCHER_DEVICE_TYPE_OFFSET..]);
        u64::from_be_bytes(device_type) == u64::from(self.product_code)
    }
}

/// The bytes of the served device ID that differ on each console.
///
/// CellGov declares the value, an ASCII text that names CellGov. No source
/// gives these bytes.
const SYNTHETIC_DEVICE_ID_UNIQUE: [u8; DEVICE_ID_UNIQUE_BYTES] = *b"CellGov!";

/// The synthetic console identity that CellGov serves.
///
/// Each value is a CellGov choice:
/// - The product code is 0x84, the last data byte of the device type that
///   CellGov serves for request 0x19002. So the two replies agree.
/// - The product sub code is 8, a value in the range 1 to 12 that the
///   kernel tests.
/// - The MAC address is 02:00:00:00:00:01, a locally administered unicast
///   address. The IEEE gives no such address to a manufacturer, so no
///   console ships with it.
/// - The channel words are 0, which lv1 reads as a console with no channel
///   data. The model has no wireless adapter, and a mask of channels can
///   show the region of a console. The kernel then uses the channels 1 to
///   11. No source gives the format of the second word, and no image read
///   shows a kernel use of it.
///
/// Facts: `topic:lv1.network.request_6_the_channels`,
/// `topic:lv1.network.4_93_kernel_s_calls_of_net_control_requests`.
pub const SYNTHETIC_CONSOLE_IDENTITY: ConsoleIdentity = ConsoleIdentity {
    product_code: 0x84,
    product_sub_code: 8,
    mac_address: 0x0200_0000_0001,
    channel_words: [0; 2],
};

#[cfg(test)]
#[path = "tests/identity_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/identity_mac_tests.rs"]
mod mac_tests;
