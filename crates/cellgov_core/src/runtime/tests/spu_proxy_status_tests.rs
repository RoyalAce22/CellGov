//! The proxy tag-group status, the queue status and the Q bit that an SPU's
//! area shows while commands of both MFC command queues are outstanding.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::MfcTagId;
use cellgov_ps3_abi::hw::spu_area::{MFC_CNTL_OFFSET, MFC_CNTL_Q};
use cellgov_ps3_abi::hw::spu_proxy::{MFC_QSTATUS_OFFSET, PRXY_TAG_STATUS_OFFSET};
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_time::GuestTicks;

use super::super::spu_area::word_of;
use super::super::spu_privilege_1::tests::{runtime, AT, SPU};
use super::super::state::Runtime;

/// The words that the windows of [`AT`] show for `Prxy_TagStatus`, for the
/// Q bit of `MFC_CNTL` and for `MFC_QStatus`.
fn shown_status(rt: &Runtime) -> (u32, bool, u32) {
    let word = |offset, size| {
        let at = GuestAddr::new(AT.area + offset);
        let bytes = rt.memory.read(ByteRange::new(at, size).unwrap()).unwrap();
        word_of(&bytes)
    };
    let problem = |offset| word(LOGICAL_SPE_PROBLEM_OFFSET + u64::from(offset), 4) as u32;
    let control = word(LOGICAL_SPE_PRIV2_OFFSET + MFC_CNTL_OFFSET, 8);
    (
        problem(PRXY_TAG_STATUS_OFFSET),
        control & MFC_CNTL_Q != 0,
        problem(MFC_QSTATUS_OFFSET),
    )
}

#[test]
fn a_command_of_the_spus_own_queue_changes_q_and_no_status_of_the_proxy_queue() {
    // Facts: `hw.spu.dma_after_stop.proxy_tag`, `hw.spu.dma_after_stop.proxy_queue`.
    /// [CBEA p:87 s:8.3.2] E is bit 0 of MFC_QStatus, and the free entries are bits 16:31.
    const EMPTY: u32 = 0x8000_0008;
    let nothing = ByteRange::new(GuestAddr::new(0), 0).unwrap();
    // The SPU's own put has tag group 1, and the proxy command has tag
    // group 2. Each row gives their times, and the words after each time.
    let rows = [
        ((10, 20), [(0b010, false, 7), (0b110, true, EMPTY)]),
        ((20, 10), [(0b110, false, EMPTY), (0b110, true, EMPTY)]),
    ];
    let both_queued = |own, proxy| {
        let mut rt = runtime();
        let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
        area.proxy.query_mask = Some(0b110);
        let put = DmaRequest::new(DmaDirection::Put, nothing, nothing, area.unit).unwrap();
        let own_put = put.with_tag_id(MfcTagId::new(1).unwrap());
        let proxy_put = put
            .with_tag_id(MfcTagId::new(2).unwrap())
            .with_proxy_queue();
        for (request, time) in [(own_put, own), (proxy_put, proxy)] {
            let completion = DmaCompletion::new(request, GuestTicks::new(time));
            rt.dma_queue.enqueue(completion, None);
        }
        rt.project_spu_area(SPU);
        assert_eq!(shown_status(&rt), (0b010, false, 7), "both queued");
        rt
    };
    for ((own, proxy), after) in rows {
        // The drain at the end of a scenario leaves the last bits too.
        let mut drained = both_queued(own, proxy);
        drained.drain_pending_dma();
        let last = (0b110, true, EMPTY);
        assert_eq!(shown_status(&drained), last, "own {own}, drained");
        let mut rt = both_queued(own, proxy);
        for (time, expected) in [10, 20].into_iter().zip(after) {
            rt.time = GuestTicks::new(time);
            assert_eq!(rt.fire_dma_completions().len(), 1);
            assert_eq!(shown_status(&rt), expected, "own {own}, at {time}");
        }
    }
}
