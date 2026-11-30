//! The drain probe reaches a transfer into the SPU thread window as a
//! drain does: through the target thread of the issuer's group.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest, MfcCommandError, TransferReach};
use cellgov_event::UnitId;
use cellgov_lv2::{GroupState, ThreadGroupTable};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_time::GuestTicks;

use super::{probe_reach, reach_transfer};
use crate::runtime::spaces::SpaceTable;

const ISSUER: UnitId = UnitId::new(1);
const PEER: UnitId = UnitId::new(2);

/// Slot 1's area: the issuer sits in slot 0 and its peer in slot 1.
const SLOT_1: u64 = 0xF010_0000;

fn groups() -> ThreadGroupTable {
    let mut groups = ThreadGroupTable::new();
    let group = groups.create(2).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(ISSUER, group, 0).expect("slot 0");
    groups.record_spu(PEER, group, 1).expect("slot 1");
    groups
}

fn transfer(direction: DmaDirection, ea: u64, len: u64) -> DmaCompletion {
    let main = ByteRange::new(GuestAddr::new(ea), len).expect("range");
    let local = ByteRange::new(GuestAddr::new(0x100), len).expect("range");
    let (src, dst) = match direction {
        DmaDirection::Put => (local, main),
        DmaDirection::Get => (main, local),
    };
    let request = DmaRequest::new(direction, src, dst, ISSUER).expect("matching sizes");
    DmaCompletion::new(request, GuestTicks::ZERO)
}

#[test]
fn the_probe_reaches_a_thread_window_transfer_as_the_drain_does() {
    let memory = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    let (spaces, groups) = (SpaceTable::default(), groups());
    for (c, drain) in [
        (
            transfer(DmaDirection::Put, SLOT_1 + 0x800, 16),
            TransferReach::Complete,
        ),
        (
            transfer(DmaDirection::Put, SLOT_1 + 0x5_400C, 4),
            TransferReach::Complete,
        ),
        (
            transfer(DmaDirection::Get, SLOT_1 + 0x5_400C, 4),
            TransferReach::Refuse(MfcCommandError::DataStorage {
                ea: SLOT_1 + 0x5_400C,
            }),
        ),
    ] {
        let reached = reach_transfer(&memory, &spaces, &groups, &c, true, &mut None);
        assert_eq!(reached, drain, "{c:?}");
        assert_eq!(
            probe_reach(&memory, &spaces, &groups, &c, true),
            drain,
            "{c:?}"
        );
    }
}
