//! The network device group's registration, its state and the changes an
//! answer carries to it.

use cellgov_mem::lanes;
use cellgov_mem::scheme::{HashedSurface, Stamp};
use cellgov_ps3_abi::lv1::network::{WakeList, TORN_DOWN_STATE_WORD};

use super::address_list::AddressListChange;
use super::multicast::MulticastList;
use super::wake_on_lan::WakeAddresses;
use super::{
    control, disconnect_port, indicator, interrupt_mask, interrupt_port, multicast, rx_dma, tx_dma,
    wlan,
};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The network device group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "network",
    hypercalls: &[
        indicator::HYPERCALLS,
        interrupt_port::HYPERCALLS,
        disconnect_port::HYPERCALLS,
        control::HYPERCALLS,
        interrupt_mask::HYPERCALLS,
        rx_dma::HYPERCALLS,
        tx_dma::HYPERCALLS,
        multicast::HYPERCALLS,
        wlan::HYPERCALLS,
    ],
    lanes: &[232..=239],
    hashed_surfaces: &[
        HashedSurface {
            name: "the network device's interrupt status indicator",
            source: Some(STATUS_INDICATOR_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the event receive port of the network device's interrupt",
            source: Some(INTERRUPT_PORT_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the network device's interrupt mask",
            source: Some(INTERRUPT_MASK_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the network device's state word that lv1's teardown stored",
            source: Some(TORN_DOWN_SOURCE),
            stamp: Stamp::Version(33),
        },
        HashedSurface {
            name: "the network device's wake on LAN address lists",
            source: Some(WAKE_ADDRESSES_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the network device's IPv4 address",
            source: Some(IP_ADDRESS_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the network device's running and queued DMA",
            source: Some(DMA_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the network device's multicast address list",
            source: Some(MULTICAST_LIST_SOURCE),
            stamp: Stamp::Version(50),
        },
    ],
};

/// The lane source of the network device's interrupt status indicator:
/// one object, whose field 1 holds the indicator's logical partition
/// address.
pub(crate) const STATUS_INDICATOR_SOURCE: u8 = 232;

/// The lane source of the event receive port that lv1 connected to the
/// network device's interrupt: one object, whose field 1 holds the port
/// id.
pub(crate) const INTERRUPT_PORT_SOURCE: u8 = 233;

/// The lane source of the network device's interrupt mask: one object,
/// whose field 1 holds the mask.
pub(crate) const INTERRUPT_MASK_SOURCE: u8 = 234;

/// The lane source of the state word that lv1's teardown stored in the
/// network device's object: one object, whose field 1 holds
/// [`TORN_DOWN_STATE_WORD`]. A device with no teardown since its last open
/// adds no term.
pub(crate) const TORN_DOWN_SOURCE: u8 = 235;

/// The lane source of the wake on LAN address lists: one object for each
/// slot that holds an address, whose field 1 holds the address, and one
/// for each list that matches every address.
pub(crate) const WAKE_ADDRESSES_SOURCE: u8 = 236;

/// The lane source of the network device's IPv4 address: one object,
/// whose field 1 holds the address. An address of 0 adds no term.
pub(crate) const IP_ADDRESS_SOURCE: u8 = 237;

/// The lane source of the network device's DMA. Field 1 of each object
/// holds a value:
/// - [`RX_DMA_OBJECT`] and [`TX_DMA_OBJECT`] hold the bus address of the
///   descriptor that the DMA started at. A DMA that does not run adds no
///   term.
/// - [`QUEUED_TX_DMA_OBJECT`] holds the r5 of the queued transmit start. An
///   empty queue adds no term.
pub(crate) const DMA_SOURCE: u8 = 238;

/// The object of [`DMA_SOURCE`] for the receive DMA.
const RX_DMA_OBJECT: u64 = 0;

/// The object of [`DMA_SOURCE`] for the transmit DMA.
const TX_DMA_OBJECT: u64 = 1;

/// The object of [`DMA_SOURCE`] for the queued start of the transmit DMA.
const QUEUED_TX_DMA_OBJECT: u64 = 2;

/// The lane source of the multicast address list: one object for each
/// slot that holds an address, whose field 1 holds the address, and one
/// after the slots for a list that matches every address.
pub(crate) const MULTICAST_LIST_SOURCE: u8 = 239;

/// The network device group's state.
///
/// The state holds these values:
/// - the interrupt status indicator that the partition set;
/// - the event receive port that lv1 connected to the device's interrupt;
/// - the interrupt mask that the partition set last, or that lv1's
///   teardown stored;
/// - whether lv1's teardown stored [`TORN_DOWN_STATE_WORD`] in the
///   device's state word after the last open;
/// - the wake on LAN address lists;
/// - the IPv4 address that the partition gave the device;
/// - the descriptor that the running receive DMA started at;
/// - the descriptor that the running transmit DMA started at;
/// - the queued start of the transmit DMA;
/// - the multicast address list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkState {
    wake_addresses: WakeAddresses,
    ip_address: u32,
    rx_dma: Option<u32>,
    tx_dma: Option<u32>,
    queued_tx_dma: Option<u64>,
    multicast_list: MulticastList,
    indicator: Option<u64>,
    interrupt_port: Option<u64>,
    interrupt_mask: Option<u64>,
    torn_down: bool,
}

impl NetworkState {
    /// The logical partition address of the network device's interrupt
    /// status indicator, or `None` when the partition set none since the
    /// device's open.
    ///
    /// lv1 counts one reference on the memory region that holds the
    /// indicator while the indicator is set. CellGov keeps no count, so a
    /// caller that needs the reference takes it from this address.
    ///
    /// Facts: `topic:lv1.network.registration`,
    /// `lv1.device_bus.teardown_steps_of_the_network_device.10`.
    pub fn status_indicator(&self) -> Option<u64> {
        self.indicator
    }

    /// The id of the event receive port that lv1 connected to the network
    /// device's interrupt, or `None` when lv1 connected no port.
    pub fn interrupt_port(&self) -> Option<u64> {
        self.interrupt_port
    }

    /// The network device's interrupt mask, or `None` when no source gives
    /// it.
    ///
    /// The mask is the one that the partition set last. lv1's teardown at
    /// the close of the device stores 0 in it, and a reopen keeps that 0.
    pub fn interrupt_mask(&self) -> Option<u64> {
        self.interrupt_mask
    }

    /// Whether lv1's teardown at the close of the device stored
    /// [`TORN_DOWN_STATE_WORD`] in the device's state word, with no open
    /// after it.
    pub fn torn_down(&self) -> bool {
        self.torn_down
    }

    /// The network device's wake on LAN address lists.
    pub fn wake_addresses(&self) -> &WakeAddresses {
        &self.wake_addresses
    }

    /// The IPv4 address that the partition gave the network device, or 0
    /// when it gave none. lv1's init stores the 0
    /// [OFW-4.93 lv1 a:0x23DF7C-0x23DF8C].
    pub fn ip_address(&self) -> u32 {
        self.ip_address
    }

    /// The bus address of the descriptor that the running receive DMA
    /// started at, or `None` when the receive DMA does not run.
    ///
    /// lv1's teardown at the close of the device stops the DMA
    /// [OFW-4.93 lv1 a:0x23E010-0x23E014].
    pub fn rx_dma(&self) -> Option<u32> {
        self.rx_dma
    }

    /// The bus address of the descriptor that the running transmit DMA
    /// started at, or `None` when the transmit DMA does not run.
    pub fn tx_dma(&self) -> Option<u32> {
        self.tx_dma
    }

    /// The r5 of the `net_start_tx_dma` call that lv1 queued while the
    /// transmit DMA ran, or `None` when the queue is empty.
    ///
    /// The queue outlives a stop of the running DMA and the close of the
    /// device. A stop with no running transmit DMA empties it.
    ///
    /// Facts: `topic:lv1.network.transmit_dma_stop_function`.
    pub fn queued_tx_dma(&self) -> Option<u64> {
        self.queued_tx_dma
    }

    /// The multicast addresses that the network device receives.
    ///
    /// A close of the device empties the list.
    pub(super) fn multicast_list(&self) -> &MulticastList {
        &self.multicast_list
    }

    /// Runs lv1's transmit DMA stop function: it stops the running DMA, or
    /// empties the queue when no transmit DMA runs.
    fn stop_tx_dma(&mut self) {
        if self.tx_dma.take().is_none() {
            self.queued_tx_dma = None;
        }
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: NetworkChange) {
        match change {
            NetworkChange::StatusIndicatorSet(address) => self.indicator = Some(address),
            NetworkChange::InterruptPortConnected(id) => self.interrupt_port = Some(id),
            NetworkChange::InterruptPortDisconnected => self.interrupt_port = None,
            NetworkChange::InterruptMaskSet(mask) => self.interrupt_mask = Some(mask),
            NetworkChange::WakeListChanged(list, change) => self.wake_addresses.apply(list, change),
            NetworkChange::IpAddressSet(address) => self.ip_address = address,
            NetworkChange::RxDmaStarted(descriptor) => self.rx_dma = Some(descriptor),
            NetworkChange::RxDmaStopped => self.rx_dma = None,
            NetworkChange::TxDmaStarted(descriptor) => self.tx_dma = Some(descriptor),
            NetworkChange::TxDmaQueued(r5) => self.queued_tx_dma = Some(r5),
            NetworkChange::TxDmaStopped => self.stop_tx_dma(),
            NetworkChange::MulticastListChanged(change) => self.multicast_list.apply(change),
            NetworkChange::SetUp => self.torn_down = false,
            NetworkChange::TornDown => {
                self.stop_tx_dma();
                self.indicator = None;
                self.interrupt_port = None;
                self.interrupt_mask = Some(0);
                self.rx_dma = None;
                self.multicast_list = MulticastList::default();
                self.torn_down = true;
            }
        }
    }

    /// The sync-state terms of every value of the state. A value that is
    /// not set adds no term.
    pub fn sync_term(&self) -> u128 {
        let indicator = self.indicator.map_or(0, |address| {
            lanes::value_term(STATUS_INDICATOR_SOURCE, 0, &address)
        });
        let port = self
            .interrupt_port
            .map_or(0, |id| lanes::value_term(INTERRUPT_PORT_SOURCE, 0, &id));
        let mask = self
            .interrupt_mask
            .map_or(0, |mask| lanes::value_term(INTERRUPT_MASK_SOURCE, 0, &mask));
        let state_word = if self.torn_down {
            lanes::value_term(TORN_DOWN_SOURCE, 0, &TORN_DOWN_STATE_WORD)
        } else {
            0
        };
        let ip_address = if self.ip_address == 0 {
            0
        } else {
            lanes::value_term(IP_ADDRESS_SOURCE, 0, &self.ip_address)
        };
        let rx_dma = self.rx_dma.map_or(0, |descriptor| {
            lanes::value_term(DMA_SOURCE, RX_DMA_OBJECT, &descriptor)
        });
        let tx_dma = self.tx_dma.map_or(0, |descriptor| {
            lanes::value_term(DMA_SOURCE, TX_DMA_OBJECT, &descriptor)
        });
        let queued_tx_dma = self.queued_tx_dma.map_or(0, |r5| {
            lanes::value_term(DMA_SOURCE, QUEUED_TX_DMA_OBJECT, &r5)
        });
        indicator
            .wrapping_add(port)
            .wrapping_add(mask)
            .wrapping_add(state_word)
            .wrapping_add(self.wake_addresses.sync_term())
            .wrapping_add(ip_address)
            .wrapping_add(rx_dma)
            .wrapping_add(tx_dma)
            .wrapping_add(queued_tx_dma)
            .wrapping_add(self.multicast_list.sync_term(MULTICAST_LIST_SOURCE, 0))
    }
}

/// A network state change that a hypercall answer carries and the hypervisor applies.
///
/// Facts: `topic:lv1.network.teardown_and_the_reopen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkChange {
    /// The call set the interrupt status indicator at this logical
    /// partition address.
    StatusIndicatorSet(u64),
    /// The call connected the event receive port with this id to the
    /// network device's interrupt.
    InterruptPortConnected(u64),
    /// The call disconnected the event receive port of the network
    /// device's interrupt.
    InterruptPortDisconnected,
    /// The call set this interrupt mask for the network device.
    InterruptMaskSet(u64),
    /// The call changed this wake on LAN address list.
    WakeListChanged(WakeList, AddressListChange),
    /// The call gave the network device this IPv4 address.
    IpAddressSet(u32),
    /// The call started the receive DMA at the descriptor at this bus
    /// address.
    RxDmaStarted(u32),
    /// The call stopped the receive DMA. No receive DMA runs after it.
    RxDmaStopped,
    /// The call started the transmit DMA at the descriptor at this bus
    /// address.
    TxDmaStarted(u32),
    /// The call queued a transmit DMA start with this r5.
    TxDmaQueued(u64),
    /// The call ran lv1's transmit DMA stop function. No transmit DMA runs
    /// after it. A queued start stays only when the transmit DMA ran
    /// before the call.
    TxDmaStopped,
    /// The call changed the multicast address list.
    MulticastListChanged(AddressListChange),
    /// lv1's open of the network device ran the device's setup. The setup
    /// stores 2 in the device's state word [OFW-4.93 lv1 a:0x23E1C8-0x23E1D4].
    SetUp,
    /// lv1's close of the network device ran the device's teardown. The
    /// device then has these values:
    /// - no transmit DMA runs [OFW-4.93 lv1 a:0x23DFC4-0x23DFE4]. A queued
    ///   start stays when the transmit DMA ran at the close, and is gone
    ///   when it did not [OFW-4.93 lv1 a:0x2438C4-0x2438D8]
    ///   [OFW-4.93 lv1 a:0x2439B4-0x2439C0];
    /// - no receive DMA runs [OFW-4.93 lv1 a:0x23E010-0x23E014];
    /// - the device has no interrupt port [OFW-4.93 lv1 a:0x23E018-0x23E020]
    ///   [OFW-4.93 lv1 a:0x23E128-0x23E138];
    /// - the device has no indicator, and its mask is 0
    ///   [OFW-4.93 lv1 a:0x23E048-0x23E060];
    /// - the multicast address list is gone [OFW-4.93 lv1 a:0x23E024-0x23E044].
    ///   The next open makes an empty one [OFW-4.93 lv1 a:0x242888-0x2428C4];
    /// - the state word is [`TORN_DOWN_STATE_WORD`]
    ///   [OFW-4.93 lv1 a:0x23E0F8-0x23E108].
    TornDown,
}

impl From<NetworkChange> for StateChange {
    fn from(change: NetworkChange) -> Self {
        StateChange::Network(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/status_indicator_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/interrupt_port_hash_tests.rs"]
mod interrupt_port_hash_tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_hash_tests.rs"]
mod interrupt_mask_hash_tests;

#[cfg(test)]
#[path = "tests/torn_down_hash_tests.rs"]
mod torn_down_hash_tests;

#[cfg(test)]
#[path = "tests/wake_on_lan_hash_tests.rs"]
mod wake_on_lan_hash_tests;
