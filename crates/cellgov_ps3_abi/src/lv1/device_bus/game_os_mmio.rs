//! The MMIO mappings that lv1 made for the GameOS kernel's boot, and the
//! captures that show them.
//!
//! [`GAME_OS_MMIO_MAPPINGS`] lists the mappings in call order.
//!
//! Facts: `topic:lv1.device_bus.4_93_kernel_s_boot_calls_of_map_device_mmio_region`.

/// The MMIO mapping that the console's lv1 made for one call of the
/// GameOS kernel's boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsMmioMapping {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the call.
    pub bus: u64,
    /// The device id of the call.
    pub device: u64,
    /// The bus address of the call.
    pub bus_address: u64,
    /// The size of the call, in bytes.
    pub size: u64,
    /// The page shift of the call.
    pub page_shift: u64,
    /// The logical partition address that lv1 gave the call.
    pub lpar_address: u64,
}

/// Each MMIO mapping of a kernel's boot calls, by firmware, in the order
/// of the calls.
///
/// The page shift is the one that the kernel's wrapper sends
/// [OFW-4.93 lv2_kernel a:0x800000000007D8B0]. The addresses are those
/// of the region counter values 7 to 10 in the encoding of
/// [`crate::lv1::memory`].
///
/// Facts: `topic:lv1.device_bus.4_93_kernel_s_boot_calls_of_map_device_mmio_region`,
/// `lv1.device_bus.mmio_address_function.9`.
pub const GAME_OS_MMIO_MAPPINGS: &[GameOsMmioMapping] = &[
    GameOsMmioMapping {
        firmware: "4.93",
        bus: 1,
        device: 1,
        bus_address: 0x301_0000,
        size: 0x1_0000,
        page_shift: 12,
        lpar_address: 0x4000_0007_0000,
    },
    GameOsMmioMapping {
        firmware: "4.93",
        bus: 1,
        device: 1,
        bus_address: 0x381_0000,
        size: 0x1_0000,
        page_shift: 12,
        lpar_address: 0x4000_0008_0000,
    },
    GameOsMmioMapping {
        firmware: "4.93",
        bus: 1,
        device: 2,
        bus_address: 0x302_0000,
        size: 0x1_0000,
        page_shift: 12,
        lpar_address: 0x4000_0009_0000,
    },
    GameOsMmioMapping {
        firmware: "4.93",
        bus: 1,
        device: 2,
        bus_address: 0x382_0000,
        size: 0x1_0000,
        page_shift: 12,
        lpar_address: 0x4000_000A_0000,
    },
];

/// The console capture of the MMIO regions of device 1 of bus 1 and the
/// mappings that lv1 holds in its second region.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const MMIO_MAP_CAPTURE: &str = "lv1_device_mmio_map";

/// The console capture of the mappings that lv1 holds in the first and
/// third MMIO regions of device 1 of bus 1.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const MMIO_LISTS_CAPTURE: &str = "lv1_device_mmio_lists";

/// The console capture of the MMIO and DMA regions of device 2 of bus 1
/// and the mappings that lv1 holds in its MMIO regions.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const MMIO_DEVICE_2_CAPTURE: &str = "lv1_device_2_regions";
