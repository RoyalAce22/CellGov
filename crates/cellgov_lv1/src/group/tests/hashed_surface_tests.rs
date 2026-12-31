use cellgov_mem::scheme::Stamp;

use super::*;
use crate::group::device_bus::DeviceBusState;
use crate::group::interrupt::io_irq_outlet::IoIrqBindingState;
use crate::group::network::NetworkState;
use crate::group::spe::{
    InterruptMaskState, LogicalSpeState, RunTimeoutState, SpeState, TransitionNotifierState,
};
use crate::group::uart::UartState;

/// One hashed surface that a group declares on a lane source. Two rows with
/// one source are two surfaces that share it.
struct Surface {
    /// The name that a failing row prints.
    name: &'static str,
    group: Group,
    source: u8,
    /// The stamp of the surface, when the row pins it.
    stamp: Option<Stamp>,
}

/// The explicit expectations let the test check the groups' declarations.
const SURFACES: &[Surface] = &[
    Surface {
        name: "device_bus DMA region",
        group: device_bus::GROUP,
        source: 177,
        stamp: None,
    },
    Surface {
        name: "device_bus DMA mapping",
        group: device_bus::GROUP,
        source: 178,
        stamp: None,
    },
    Surface {
        name: "device_bus storage bus open",
        group: device_bus::GROUP,
        source: 179,
        stamp: None,
    },
    Surface {
        name: "device_bus storage bus port",
        group: device_bus::GROUP,
        source: 180,
        stamp: None,
    },
    Surface {
        name: "device_bus storage device open",
        group: device_bus::GROUP,
        source: 181,
        stamp: Some(Stamp::Version(34)),
    },
    Surface {
        name: "device_bus storage device port",
        group: device_bus::GROUP,
        source: 182,
        stamp: Some(Stamp::Version(34)),
    },
    Surface {
        name: "device_bus MMIO mapping",
        group: device_bus::GROUP,
        source: 183,
        stamp: Some(Stamp::Version(34)),
    },
    Surface {
        name: "device_bus MMIO page shift",
        group: device_bus::GROUP,
        source: 184,
        stamp: Some(Stamp::Version(35)),
    },
    Surface {
        name: "device_bus DMA block",
        group: device_bus::GROUP,
        source: 188,
        stamp: None,
    },
    Surface {
        name: "gpu open",
        group: gpu::GROUP,
        source: 216,
        stamp: Some(Stamp::Version(37)),
    },
    Surface {
        name: "gpu regions",
        group: gpu::GROUP,
        source: 217,
        stamp: None,
    },
    Surface {
        name: "gpu memory allocation",
        group: gpu::GROUP,
        source: 218,
        stamp: None,
    },
    Surface {
        name: "gpu context",
        group: gpu::GROUP,
        source: 219,
        stamp: None,
    },
    Surface {
        name: "gpu I/O segment",
        group: gpu::GROUP,
        source: 220,
        stamp: None,
    },
    Surface {
        name: "gpu I/O page table entry",
        group: gpu::GROUP,
        source: 221,
        stamp: None,
    },
    Surface {
        name: "gpu context control",
        group: gpu::GROUP,
        source: 222,
        stamp: None,
    },
    Surface {
        name: "gpu shared device",
        group: gpu::GROUP,
        source: 223,
        stamp: None,
    },
    Surface {
        name: "gpu tile region",
        group: gpu::GROUP,
        source: 224,
        stamp: None,
    },
    Surface {
        name: "gpu zcull region",
        group: gpu::GROUP,
        source: 224,
        stamp: None,
    },
    Surface {
        name: "network status indicator",
        group: network::GROUP,
        source: 232,
        stamp: None,
    },
    Surface {
        name: "network interrupt port",
        group: network::GROUP,
        source: 233,
        stamp: None,
    },
    Surface {
        name: "network interrupt mask",
        group: network::GROUP,
        source: 234,
        stamp: None,
    },
    Surface {
        name: "network torn down",
        group: network::GROUP,
        source: 235,
        stamp: None,
    },
];

#[test]
fn each_source_has_only_its_listed_surfaces() {
    assert_eq!(SURFACES.len(), 23);
    for row in SURFACES {
        let listed = SURFACES.iter().filter(|other| other.source == row.source);
        let surfaces: Vec<_> = row
            .group
            .hashed_surfaces
            .iter()
            .filter(|surface| surface.source == Some(row.source))
            .collect();
        assert_eq!(
            surfaces.len(),
            listed.count(),
            "{}: surfaces of group {} on source {}",
            row.name,
            row.group.name,
            row.source
        );
        if let Some(stamp) = row.stamp {
            assert_eq!(
                surfaces[0].stamp, stamp,
                "{}: stamp of source {}",
                row.name, row.source
            );
        }
        assert!(
            row.group
                .lanes
                .iter()
                .any(|range| range.contains(&row.source)),
            "{}: source {} is outside the lanes {:?} of group {}",
            row.name,
            row.source,
            row.group.lanes,
            row.group.name
        );
    }
}

/// Each state type's name and the sync term of its default value.
fn default_states() -> Vec<(&'static str, u128)> {
    vec![
        ("DeviceBusState", DeviceBusState::default().sync_term()),
        (
            "IoIrqBindingState",
            IoIrqBindingState::default().sync_term(),
        ),
        ("NetworkState", NetworkState::default().sync_term()),
        ("LogicalSpeState", LogicalSpeState::default().sync_term()),
        ("SpeState", SpeState::default().sync_term()),
        (
            "InterruptMaskState",
            InterruptMaskState::default().sync_term(),
        ),
        ("RunTimeoutState", RunTimeoutState::default().sync_term()),
        (
            "TransitionNotifierState",
            TransitionNotifierState::default().sync_term(),
        ),
        ("UartState", UartState::default().sync_term()),
    ]
}

#[test]
fn every_empty_state_adds_no_term() {
    let states = default_states();
    assert_eq!(states.len(), 9);
    for (name, term) in states {
        assert_eq!(term, 0, "{name}::default().sync_term()");
    }
}
