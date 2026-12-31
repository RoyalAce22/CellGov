//! The state of an SPU's area that no unit holds: the written bytes of the
//! local store, `MFC_CNTL` and the hash terms.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_exec::{
    ChannelPort, ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit,
    MfcTranslationError, UnitStatus, UnsourcedChannels,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{SPU_RD_EVENT_STAT, SPU_RD_SIG_NOTIFY_1};
use cellgov_time::{Budget, GuestTicks};

use super::super::spu_privilege_1::tests::{runtime, SPU};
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
        mfc_dar: None,
        proxy: ProxyCommands::default(),
        written: WrittenBytes::default(),
        mfc: MfcControl::default(),
        control: ControlState::default(),
        config: 0,
        channels: ChannelAccess::default(),
        taken_intr_message: None,
        held: false,
        started: false,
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
    assert_eq!(mfc.load(true), (Q, Q | SS));
    assert_eq!(mfc.load(false), (0, Q | SS));
    assert!(mfc.queues_run());
    let stores = [
        // Suspend.
        (1, (Q | SS, Q | SS), false),
        // Sm keeps the queues suspended.
        (0x10, (Q | SS, Q | SS), false),
        // Purge and Dh, with Sc 0.
        (0x8_0000_8000, (Q | PS, Q | SS | PS), false),
        (0, (Q, Q | SS), true),
    ];
    for (value, load, runs) in stores {
        mfc = mfc.stored(value);
        assert_eq!(mfc.load(true), load, "after {value:#x}");
        assert_eq!(mfc.queues_run(), runs, "after {value:#x}");
        assert_eq!(mfc.decrementer_halted, value >> 35 & 1 != 0, "{value:#x}");
    }
}

/// A unit that holds a list command.
#[derive(Clone)]
struct HoldsList(FakeIsaUnit);

impl ExecutionUnit for HoldsList {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Finished
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.0.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn holds_list(&self) -> bool {
        true
    }
}

#[test]
fn a_faulted_spu_answers_no_access_to_its_area() {
    let mut rt = runtime();
    let mut area = rt.spu_areas.0[&SPU].clone();
    area.written.insert(0, 4);
    let word = &0_u32.to_be_bytes()[..];
    // The model answers each access while the SPU has no fault.
    let rows = [
        (0, Some(word)),
        (problem(SPU_IN_MBOX_OFFSET), Some(word)),
        (0, None),
    ];
    let check = |rt: &Runtime, (offset, store)| {
        rt.check_spu_area_access(SPU, &area, (offset, 4), store, None)
    };
    for row in rows {
        assert_eq!(check(&rt, row), Ok(()), "{row:x?}");
    }
    rt.set_unit_status_override(area.unit, UnitStatus::Faulted);
    for row in rows {
        let refusal = Err((row.0, SpuAreaRefusal::SpuFaulted));
        assert_eq!(check(&rt, row), refusal, "{row:x?}");
    }
}

#[test]
fn a_store_that_suspends_or_purges_a_queue_with_a_command_is_refused() {
    const SM: u64 = 0x10;
    const PC: u64 = 0x8000;
    let mut rt = runtime();
    let area = rt.spu_areas.0[&SPU].clone();
    let check = |rt: &Runtime, value: u64| {
        let register = (LOGICAL_SPE_PRIV2_OFFSET + MFC_CNTL_OFFSET, 8);
        rt.check_spu_area_access(SPU, &area, register, Some(&value.to_be_bytes()), None)
            .map_err(|(_, refusal)| refusal)
    };
    // The store, and the bits that the model refuses while the queue holds
    // a command.
    // [CBEA p:227 s:15.10] Sc has no effect when Sm is 1, but Pc has an effect.
    let rows = [
        (0, None),
        (1, Some(1)),
        (SM, None),
        (SM | 1, None),
        (PC, Some(PC)),
        (PC | 1, Some(PC | 1)),
        (PC | SM | 1, Some(PC)),
    ];
    for (value, _) in rows {
        assert_eq!(check(&rt, value), Ok(()), "{value:#x}, an empty queue");
    }
    let bytes = ByteRange::new(GuestAddr::new(0), 16).unwrap();
    let queue = |rt: &mut Runtime, unit| {
        let request = DmaRequest::new(DmaDirection::Get, bytes, bytes, unit).unwrap();
        rt.dma_queue
            .enqueue(DmaCompletion::new(request, GuestTicks::new(1)), None);
    };
    // Each MFC has its own queues.
    queue(&mut rt, UnitId::new(99));
    for (value, _) in rows {
        assert_eq!(
            check(&rt, value),
            Ok(()),
            "{value:#x}, another MFC's command"
        );
    }
    queue(&mut rt, area.unit);
    for (value, refused) in rows {
        let expected = refused.map_or(Ok(()), |bits| Err(SpuAreaRefusal::StoreBits(bits)));
        assert_eq!(check(&rt, value), expected, "{value:#x}, a queued command");
    }
    // A list that waits in the SPU is a command of the queue.
    let mut listing = area.clone();
    listing.unit = rt.register_unit_with(|id| HoldsList(FakeIsaUnit::new(id, vec![])));
    let control = Some(&SM.to_be_bytes()[..]);
    let register = (LOGICAL_SPE_PRIV2_OFFSET + MFC_CNTL_OFFSET, 8);
    let purge = rt.check_spu_area_access(SPU, &listing, register, Some(&PC.to_be_bytes()), None);
    let keep = rt.check_spu_area_access(SPU, &listing, register, control, None);
    let refusal = (register.0, SpuAreaRefusal::StoreBits(PC));
    assert_eq!((purge, keep), (Err(refusal), Ok(())), "a list in the SPU");
    // A store to another register suspends no queue.
    let in_mbox = (problem(SPU_IN_MBOX_OFFSET), 4);
    let stored = rt.check_spu_area_access(SPU, &area, in_mbox, Some(&1_u32.to_be_bytes()), None);
    assert_eq!(stored, Ok(()));
}

/// A unit with these channel marks.
#[derive(Clone)]
struct Marked(FakeIsaUnit, UnsourcedChannels);

impl ExecutionUnit for Marked {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Finished
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.0.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn unsourced_channels(&self) -> UnsourcedChannels {
        self.1
    }
}

#[test]
fn a_run_with_no_area_adds_no_term_and_each_field_of_an_area_moves_it() {
    let units = UnitRegistry::new();
    assert_eq!(SpuAreas::default().sync_term(&units), 0);
    let term = |spu, area| SpuAreas(BTreeMap::from([(spu, area)]), None).sync_term(&units);
    let changes: [fn(&mut SpuArea); 45] = [
        |a| a.mfc_dar = Some(0),
        |a| a.mfc_dar = Some(1),
        |a| a.taken_intr_message = Some(0),
        |a| a.taken_intr_message = Some(1),
        |a| a.proxy.query_mask = 1,
        |a| a.control.privileged = 4,
        |a| a.control.sync = Some(0),
        |a| a.control.sync = Some(1),
        |a| a.started = true,
        |a| a.proxy.sequence = ProxySequence::LocalStore { lsa: 0 },
        |a| a.proxy.sequence = ProxySequence::LocalStore { lsa: 1 },
        |a| a.proxy.sequence = ProxySequence::Address { lsa: 0, ea: 1 },
        |a| a.proxy.sequence = ProxySequence::Address { lsa: 0, ea: 2 },
        |a| a.proxy.sequence = ProxySequence::Address { lsa: 1, ea: 1 },
        |a| a.proxy.sequence = ProxySequence::AddressHigh { lsa: 0, eah: 1 },
        |a| a.proxy.sequence = ProxySequence::AddressHigh { lsa: 0, eah: 2 },
        |a| a.proxy.sequence = ProxySequence::AddressHigh { lsa: 1, eah: 1 },
        |a| {
            a.proxy.sequence = ProxySequence::SizeAndTag {
                lsa: 0,
                ea: 1,
                size_tag: 1,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::SizeAndTag {
                lsa: 0,
                ea: 1,
                size_tag: 2,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::SizeAndTag {
                lsa: 0,
                ea: 2,
                size_tag: 1,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::SizeAndTag {
                lsa: 1,
                ea: 1,
                size_tag: 1,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::Command {
                lsa: 0,
                ea: 1,
                command: 1,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::Command {
                lsa: 0,
                ea: 1,
                command: 2,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::Command {
                lsa: 0,
                ea: 2,
                command: 1,
            }
        },
        |a| {
            a.proxy.sequence = ProxySequence::Command {
                lsa: 1,
                ea: 1,
                command: 1,
            }
        },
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
        |a| a.channels.past_oldest = true,
        |a| a.held = true,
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

    // The channel marks of the unit behind an area move its term too.
    let marked = |port: Option<ChannelPort>| {
        let mut marks = UnsourcedChannels::default();
        if let Some(port) = port {
            marks.insert(port);
        }
        let mut units = UnitRegistry::new();
        let unit = units.register_with(|id| Marked(FakeIsaUnit::new(id, vec![]), marks));
        let mut marked = area();
        marked.unit = unit;
        SpuAreas(BTreeMap::from([(0, marked)]), None).sync_term(&units)
    };
    let mut terms = [
        None,
        Some(ChannelPort::Count(SPU_RD_SIG_NOTIFY_1)),
        Some(ChannelPort::Data(SPU_RD_SIG_NOTIFY_1)),
        Some(ChannelPort::Data(SPU_RD_EVENT_STAT)),
    ]
    .map(marked)
    .to_vec();
    terms.sort_unstable();
    terms.dedup();
    assert_eq!(terms.len(), 4);

    let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 1);
    let no_area = rt.sync_state_hash();
    rt.spu_areas.0.insert(0, area());
    assert_ne!(rt.sync_state_hash(), no_area);
}
