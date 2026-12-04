use cellgov_mem::scheme::Stamp;

use super::*;
use crate::group::device_bus::DeviceBusState;
use crate::group::interrupt::io_irq_outlet::IoIrqBindingState;
use crate::group::network::NetworkState;
use crate::group::spe::{
    InterruptMaskState, LogicalSpeState, RunTimeoutState, SpeState, TransitionNotifierState,
};
use crate::group::uart::UartState;

/// One hashed surface that a group declares on a lane source of its own.
struct Surface {
    /// The name that a failing row prints.
    name: &'static str,
    /// The group that declares the surface.
    group: Group,
    /// The lane source of the surface.
    source: u8,
    /// The stamp of the surface, when the row pins it.
    stamp: Option<Stamp>,
}

/// The surfaces that each have one lane source. The list is explicit, so
/// that the check of exactly one surface for each source does not read
/// its expectations from the groups.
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
        name: "device_bus freed pool",
        group: device_bus::GROUP,
        source: 185,
        stamp: Some(Stamp::Version(36)),
    },
    Surface {
        name: "gpu open",
        group: gpu::GROUP,
        source: 216,
        stamp: Some(Stamp::Version(37)),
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
fn each_listed_surface_is_on_its_own_source() {
    assert_eq!(SURFACES.len(), 14);
    for row in SURFACES {
        let surfaces: Vec<_> = row
            .group
            .hashed_surfaces
            .iter()
            .filter(|surface| surface.source == Some(row.source))
            .collect();
        assert_eq!(
            surfaces.len(),
            1,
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
    assert_eq!(gpu::GROUP.hashed_surfaces.len(), 1, "gpu surface count");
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
