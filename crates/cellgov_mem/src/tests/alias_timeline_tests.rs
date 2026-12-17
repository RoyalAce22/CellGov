//! A register store of a batch sees the bytes of every earlier alias of the
//! batch, whether or not the later writes have aliases of their own.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;
/// Two addresses outside it, for the writes of the batch.
const FIRST: u64 = 0x2000;
const SECOND: u64 = 0x2800;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

fn write(addr: u64, bytes: [u8; 4]) -> StagedWrite {
    StagedWrite::new(range(addr, 4), &bytes)
}

/// A rule that takes a store only while the window holds the bytes 7, 7,
/// 7, 7 at [`INSIDE`].
fn take_if_window_holds_sevens(
    words: &mut [RegisterWord],
    _: usize,
    store: RegisterStore,
    view: DmaView<'_>,
) -> bool {
    let bus_address = WINDOW.bus_address + (INSIDE - WINDOW.real);
    if view.read_be_u32(WINDOW.bus, WINDOW.device, bus_address) != Some(0x0707_0707) {
        return false;
    }
    words[0] = RegisterWord::known(store.value);
    true
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        take_if_window_holds_sevens,
        None,
    )
    .unwrap();
    mem
}

#[test]
fn a_register_store_sees_the_aliases_before_it_whatever_aliases_the_later_writes_have() {
    let sevens = || write(INSIDE, [7; 4]);
    let harmless = || write(SECOND + 0x100, [0; 4]);
    let refused = Err(MemError::RegisterStoreRefused { real: WORD });
    // Each case gives the aliases of the two writes: a write at `FIRST`,
    // then a register store.
    type Case = (&'static str, Vec<Vec<StagedWrite>>, Result<(), MemError>);
    let cases: [Case; 4] = [
        ("no aliases", vec![], refused),
        (
            "the alias of the first write only",
            vec![vec![sevens()], vec![]],
            Ok(()),
        ),
        (
            "an alias of each write",
            vec![vec![sevens()], vec![harmless()]],
            Ok(()),
        ),
        (
            "the alias of the store only",
            vec![vec![], vec![sevens()]],
            refused,
        ),
    ];
    for (name, aliases, expected) in cases {
        let mem = memory();
        let mut staging = StagingMemory::new();
        staging.stage(write(FIRST, [1; 4]));
        staging.stage(write(WORD, [0, 0, 0, 1]));
        let checked = staging.check_drain_with_aliases(&mem, &aliases);
        staging.clear();
        assert_eq!(checked, expected, "{name}");
    }
}
