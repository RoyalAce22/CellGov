//! The state of an SPU's area that no unit holds: the written bytes of the
//! local store, `MFC_CNTL` and the hash terms.

use cellgov_exec::MfcTranslationError;
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

use super::*;

fn area() -> SpuArea {
    SpuArea {
        at: SpuAreaBases {
            area: 0x200_0030_0000,
            privilege_1: 0x200_0040_C000,
        },
        unit: UnitId::new(2),
        translate: |_, _, ea, _| Err(MfcTranslationError::Segment { ea }),
        slb: MfcSlb::default(),
        interrupts: InterruptStatus::default(),
        mfc_dsisr: 0,
        written: WrittenBytes::default(),
        mfc: MfcControl::default(),
        config: 0,
        channels: ChannelAccess::default(),
        held: false,
        released: false,
    }
}

#[test]
fn the_written_bytes_join_and_the_first_unwritten_byte_ends_a_load() {
    let mut written = WrittenBytes::default();
    assert_eq!(written.first_unwritten(8, 12), Some(8));
    for (start, end) in [(8, 12), (0, 4), (20, 24), (4, 8)] {
        written.insert(start, end);
    }
    assert_eq!(written.0, BTreeMap::from([(0, 12), (20, 24)]));
    written.insert(10, 22);
    assert_eq!(written.0, BTreeMap::from([(0, 24)]));
    written.insert(32, 40);
    let cases = [
        ((0, 24), None),
        ((16, 32), Some(24)),
        ((24, 32), Some(24)),
        ((28, 32), Some(28)),
        ((32, 40), None),
        ((36, 44), Some(40)),
    ];
    for ((start, end), unwritten) in cases {
        assert_eq!(
            written.first_unwritten(start, end),
            unwritten,
            "{start}..{end}"
        );
    }
}

#[test]
fn mfc_control_follows_each_store_of_the_kernels_suspend_and_purge() {
    const Q: u64 = 0x4000;
    const SS: u64 = 0x300;
    const PS: u64 = 0x300_0000;
    let mut mfc = MfcControl::default();
    // [CBEA p:228 s:15.10] Ps is bits 38:39.
    // [CBEA p:229 s:15.10] Q is bit 49, and Ss is bits 54:55.
    assert_eq!(mfc.load(), (Q, Q | SS));
    let stores = [
        // Suspend.
        (1, (Q | SS, Q | SS)),
        // Sm keeps the queues suspended.
        (0x10, (Q | SS, Q | SS)),
        // Purge and Dh, with Sc 0.
        (0x8_0000_8000, (Q | PS, Q | SS | PS)),
        (0, (Q, Q | SS)),
    ];
    for (value, load) in stores {
        mfc = mfc.stored(value);
        assert_eq!(mfc.load(), load, "after {value:#x}");
        assert_eq!(mfc.decrementer_halted, value >> 35 & 1 != 0, "{value:#x}");
    }
}

#[test]
fn a_run_with_no_area_adds_no_term_and_each_field_of_an_area_moves_it() {
    assert_eq!(SpuAreas::default().sync_term(), 0);
    let term = |spu, area| SpuAreas(BTreeMap::from([(spu, area)])).sync_term();
    let changes: [fn(&mut SpuArea); 23] = [
        |a| a.at.area += 0x8_0000,
        |a| a.at.privilege_1 += 0x2000,
        |a| a.unit = UnitId::new(3),
        |a| a.slb.index = 0,
        |a| a.slb.entries[0].esid = 1,
        |a| a.slb.entries[0].vsid = 1,
        |a| a.slb.entries[1].esid = 1,
        |a| a.slb.entries[1].vsid = 1,
        |a| a.interrupts.0[0] = 1,
        |a| a.interrupts.0[1] = 1,
        |a| a.interrupts.0[2] = 1,
        |a| a.mfc_dsisr = 1,
        |a| a.written.insert(0, 4),
        |a| a.mfc.suspended = true,
        |a| a.mfc.purged = true,
        |a| a.mfc.decrementer_halted = true,
        |a| a.config = 1,
        |a| a.channels.index = 0,
        |a| a.channels.counts = 0,
        |a| a.channels.data = 0,
        |a| a.channels.past_oldest = true,
        |a| a.held = true,
        |a| a.released = true,
    ];
    let mut terms = vec![term(0, area()), term(1, area())];
    for change in changes {
        let mut changed = area();
        change(&mut changed);
        terms.push(term(0, changed));
    }
    let count = terms.len();
    terms.sort_unstable();
    terms.dedup();
    assert_eq!(terms.len(), count);

    let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 1);
    let no_area = rt.sync_state_hash();
    rt.spu_areas.0.insert(0, area());
    assert_ne!(rt.sync_state_hash(), no_area);
}
