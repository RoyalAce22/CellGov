//! The events that a group's exception queue gets for two refused commands
//! of one SPU.

use cellgov_dma::{
    DmaCompletion, DmaDirection, DmaRequest, InvalidMfcCommand, MfcCommandError, MfcParameters,
};
use cellgov_exec::FakeIsaUnit;
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::spu::{MfcTagId, MFC_PUT};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::{Budget, GuestTicks};

use crate::runtime::state::Runtime;

const QUEUE: u32 = 0x8500_0001;

/// Two addresses in segments that no region holds.
const FAULTS: [u64; 2] = [0x2000_0000, 0x3000_0000];

/// [OFW-4.93 lv2_kernel a:0x800000000003B2CC-0x800000000003B544] the function sends an event in each call, also when it recorded an earlier exception of the thread, but none when a global value and a field of the group are both nonzero.
/// [CBE-Handbook p:117 s:4.3.7.1] after the first outstanding exception, the MFC gets every other translation exception as a miss and stalls the command.
#[test]
fn behind_a_translation_fault_a_command_error_sends_a_second_event_and_a_second_fault_none() {
    let unaligned = InvalidMfcCommand {
        word: MFC_PUT,
        params: MfcParameters {
            lsa: 0,
            eah: 0,
            eal: 0,
            size: 3,
            tag: 2,
        },
        error: MfcCommandError::SizeUnaligned(3),
    };
    let segment = (event::EXCEPTION_MFC_SEGMENT, FAULTS[0]);
    let alignment = (event::EXCEPTION_DMA_ALIGNMENT, 0);
    // (the second command, or None for a second translation fault, and the
    // events as cause and MFC_DAR word).
    for (second, want) in [
        (Some(unaligned), &[segment, alignment][..]),
        (None, &[segment][..]),
    ] {
        let mut rt = Runtime::new(GuestMemory::new(0x200), Budget::new(4), 100);
        let unit = rt
            .registry_mut()
            .register_with(|id| FakeIsaUnit::new(id, vec![]));
        let host = rt.lv2_host_mut();
        assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
        let groups = host.thread_groups_mut();
        let group = groups.create(1).expect("a group id");
        groups.get_mut(group).expect("the group").state = GroupState::Running;
        groups.record_spu(unit, group, 0).expect("slot 0");
        assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));

        let put = |tag, to| {
            let span = |addr| ByteRange::new(GuestAddr::new(addr), 4).expect("fits");
            DmaRequest::new(DmaDirection::Put, span(0x100), span(to), unit)
                .expect("equal lengths")
                .with_tag_id(MfcTagId::new(tag).expect("in range"))
        };
        let first = DmaCompletion::new(put(1, FAULTS[0]), GuestTicks::new(10));
        rt.dma_queue.enqueue(first, None);
        let at = GuestTicks::new(20);
        match second {
            Some(command) => rt.dma_queue.enqueue_invalid(at, unit, command),
            None => {
                let fault = DmaCompletion::new(put(2, FAULTS[1]), at);
                rt.dma_queue.enqueue(fault, None)
            }
        };
        rt.land_issuer_dma(unit);

        let events: Vec<(u32, u64)> = rt
            .lv2_host()
            .event_queues()
            .lookup(QUEUE)
            .expect("the queue")
            .iter()
            .map(|e| (e.data2 as u32, e.data3))
            .collect();
        assert_eq!(events, want, "second command {second:?}");
        assert_eq!(rt.take_mfc_exception(), None, "second command {second:?}");
    }
}
