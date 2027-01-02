//! A disk completion's event tests the bitmap as the sectors leave it.

use super::*;

#[test]
fn an_event_tests_the_mask_that_the_sectors_put_in_the_bitmap() {
    // Each row: the mask before the completion, and the mask in the sector.
    for (before, landed) in [(0, PLUG_BIT), (PLUG_BIT, 0)] {
        let mut rt = runtime_with_request(1_000);
        let doubleword = |address| ByteRange::new(GuestAddr::new(address), 8).expect("a range");
        let mask = doubleword(BITMAP + IRQ_MASK_OFFSET);
        rt.memory
            .apply_commit(mask, &before.to_be_bytes())
            .expect("the mask");
        let over_the_bitmap = StorageRequest {
            buffer: BITMAP,
            ..request(1_000)
        };
        let requested: StateChange = StorageChange::DeviceRequested(over_the_bitmap).into();
        rt.hypervisor.apply_change_unchecked(requested);
        let mut sector = vec![0xFF; 512];
        let at = IRQ_MASK_OFFSET as usize;
        sector[at..at + 8].copy_from_slice(&landed.to_be_bytes());
        rt.set_sector_source(DEVICE, 2, Arc::new(SectorBytes(sector)));
        register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        let mut step = rt.step().expect("the pause");
        rt.commit_step(&mut step).expect("commit");
        rt.time = GuestTicks::new(1_000);
        rt.fire_storage_completion();
        assert_eq!(only_request(&rt).completion, Some(0), "{landed:#x}");
        let paused = rt.hypervisor().groups().interrupt().paused().thread(1);
        assert_eq!(paused.is_none(), landed == PLUG_BIT, "{landed:#x}");
        // lv1 writes its own status doubleword over the bytes of the sector.
        let status = rt.memory.read(doubleword(BITMAP)).expect("the status");
        assert_eq!(status.as_ref(), PLUG_BIT.to_be_bytes(), "{landed:#x}");
    }
}
