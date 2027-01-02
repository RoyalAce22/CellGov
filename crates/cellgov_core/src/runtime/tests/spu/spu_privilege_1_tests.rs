//! The interrupt status and fault registers of a stopped SPU, as a
//! hypervisor handler reads and clears them. The capture
//! `spu_raw_lifecycle` gives the words of an idle SPU.

use cellgov_effects::WritePayload;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit, MfcAccess,
    MfcTranslationError, OutMailboxes, ProblemStateError, UnitStatus,
};
use cellgov_lv1::{AddressSpace, AddressSpaceChange, EnabledSpe, LogicalSpe, SpeChange};
use cellgov_mem::{GuestAddr, GuestMemory, PageSize, RegionAccess};
use cellgov_ps3_abi::hw::spu::{SPU_IN_MBOX_DEPTH, SPU_IN_MBOX_OFFSET, SPU_OUT_MBOX_OFFSET};
use cellgov_ps3_abi::hw::spu_area::SPU_OUT_INTR_MBOX_OFFSET;
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_time::{Budget, GuestTicks};

use super::super::spu_area::{SpuAreaBases, SPU_AREA_LABEL, SPU_AREA_WINDOWS};
use super::*;

pub(in crate::runtime) const SPU: u64 = 3;
pub(in crate::runtime) const AT: SpuAreaBases = SpuAreaBases {
    area: 0x200_0008_0000,
    privilege_1: 0x200_0040_2000,
};

/// A stopped unit with SPE problem state.
#[derive(Clone)]
struct StoppedSpu {
    unit: FakeIsaUnit,
    /// The message in the outbound interrupt mailbox.
    message: Option<u32>,
}

impl ExecutionUnit for StoppedSpu {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.unit.unit_id()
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
        self.unit.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn spu_status(&self) -> Option<u32> {
        Some(0)
    }

    fn request_stop(&mut self, _waiting: bool) -> Result<(), ProblemStateError> {
        Ok(())
    }

    fn connect_out_intr_mbox(&mut self) -> Result<(), ProblemStateError> {
        Ok(())
    }

    fn read_out_intr_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        Ok(self.message.take())
    }

    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        Ok(None)
    }

    fn out_mailboxes(&self) -> Option<OutMailboxes> {
        Some(OutMailboxes {
            out_mbox: None,
            out_intr_mbox: self.message,
        })
    }
}

/// A runtime with a stopped SPU behind [`AT`].
pub(in crate::runtime) fn runtime() -> Runtime {
    let memory = GuestMemory::from_regions(vec![]).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(1), 1);
    open_stopped_spu(&mut rt);
    rt
}

/// Puts a stopped SPU behind [`AT`] of `rt`.
pub(in crate::runtime) fn open_stopped_spu(rt: &mut Runtime) {
    open_spu_that_wrote(rt, None);
}

/// Puts a stopped SPU behind [`AT`] of `rt`, with `message` in its outbound
/// interrupt mailbox.
pub(in crate::runtime) fn open_spu_that_wrote(rt: &mut Runtime, message: Option<u32>) {
    let area = SPU_AREA_WINDOWS.map(|(at, len)| (AT.area + at, len, SPU_AREA_LABEL));
    let privilege_1 =
        SPU_PRIVILEGE_1_WINDOWS.map(|(at, len)| (AT.privilege_1 + at, len, SPU_PRIVILEGE_1_LABEL));
    for (base, len, label) in area.into_iter().chain(privilege_1) {
        let access = RegionAccess::ReservedStrict;
        rt.memory
            .install_region_with_access(base, len as usize, label, PageSize::Page4K, access)
            .unwrap();
    }
    let unit = rt.register_unit_with(|id| StoppedSpu {
        unit: FakeIsaUnit::new(id, vec![]),
        message,
    });
    rt.open_spu_area(SPU, AT, unit, |_, _, ea, _| {
        Err(MfcTranslationError::Segment { ea })
    })
    .unwrap();
}

/// Constructs the address space of the SPEs that [`enabled`] gives.
pub(in crate::runtime) fn construct_space(rt: &mut Runtime) {
    let space = AddressSpace {
        vas_id: 2,
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    };
    rt.hypervisor
        .apply_change_unchecked(AddressSpaceChange::Constructed(space).into());
}

/// The changes that construct the logical SPE `id` and enable it on [`SPU`].
pub(in crate::runtime) fn enabled(id: u64) -> Vec<SpeChange> {
    let spe = LogicalSpe {
        id,
        spe_type: 0,
        vas_id: 2,
        area: 0x0000_4C00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x1100_0000,
    };
    let on_spu = EnabledSpe { spe: id, spu: SPU };
    vec![SpeChange::Constructed(spe), SpeChange::Enabled(on_spu)]
}

/// The runtime of [`runtime`] after a commit that saw the logical SPE `id`
/// enabled on [`SPU`].
pub(in crate::runtime) fn runtime_with_spe(id: u64) -> Runtime {
    let mut rt = runtime();
    construct_space(&mut rt);
    for change in enabled(id) {
        rt.hypervisor.apply_change_unchecked(change.into());
    }
    rt.route_spu_area_stores(AddressSpaceId::BOOT, &[]);
    rt
}

/// The doubleword at `offset` of the privilege 1 area, or `None` when the
/// memory holds no bytes there.
pub(in crate::runtime) fn load(rt: &Runtime, offset: u64) -> Option<u64> {
    let range = ByteRange::new(GuestAddr::new(AT.privilege_1 + offset), 8).unwrap();
    let bytes = rt.memory.read(range)?;
    Some(u64::from_be_bytes(bytes[..].try_into().unwrap()))
}

fn statuses(rt: &Runtime) -> [Option<u64>; 3] {
    INT_STAT_OFFSETS.map(|offset| load(rt, offset))
}

fn store(at: u64, bytes: &[u8]) -> Effect {
    Effect::shared_write(
        ByteRange::new(GuestAddr::new(at), bytes.len() as u64).unwrap(),
        WritePayload::from_slice(bytes),
        UnitId::new(0),
        GuestTicks::ZERO,
    )
}

/// Lands a store of `bytes` at `offset`, as the answer to a hypercall does.
fn hypervisor_store(rt: &mut Runtime, offset: u64, bytes: &[u8]) {
    let effect = store(AT.privilege_1 + offset, bytes);
    rt.land_hypervisor_writes(AddressSpaceId::BOOT, UnitId::new(0), &[effect]);
}

/// Commits a store of one message to `SPU_In_Mbox`.
fn send(rt: &mut Runtime) {
    let at = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_IN_MBOX_OFFSET);
    rt.route_spu_area_stores(AddressSpaceId::BOOT, &[store(at, &[0; 4])]);
}

/// The low words that the console's status calls gave: class 0 of a new
/// Raw SPU, class 2 of a new one, and class 2 after a clear of each bit.
fn console_words() -> [u64; 3] {
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    [30, 77, 55].map(|word| {
        let bytes = &payload[4 * word..4 * word + 4];
        u64::from(u32::from_be_bytes(bytes.try_into().unwrap()))
    })
}

#[test]
fn a_new_spu_holds_the_consoles_status_words_and_no_word_that_no_source_gives() {
    let [class_0, class_2, _] = console_words();
    let rt = runtime();
    // lv1's reset clears class 1 with the others, and stores 0 to
    // MFC_DSISR [OFW-4.93 lv1 a:0x2F8AC8-0x2F8AE4] [OFW-4.93 lv1 a:0x3AFA44].
    assert_eq!(statuses(&rt), [Some(class_0), Some(0), Some(class_2)]);
    assert_eq!(load(&rt, MFC_DSISR_OFFSET), Some(0));
    // MFC_DAR, MFC_DSIPR, MFC_LSCRR and MFC_CER.
    for offset in [0x620, 0x800, 0x810, 0xC00] {
        assert_eq!(load(&rt, offset), None, "{offset:#x}");
    }
}

#[test]
fn the_mailbox_threshold_bit_stays_until_a_clear_and_comes_back_while_the_mailbox_is_empty() {
    let [.., class_2, after_clear] = console_words();
    let stat = INT_STAT_OFFSETS[2];
    let mut rt = runtime();
    hypervisor_store(&mut rt, stat, &u64::MAX.to_be_bytes());
    assert_eq!(load(&rt, stat), Some(after_clear));

    // A store from another address space reaches no SPU.
    let in_mbox = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_IN_MBOX_OFFSET);
    rt.route_spu_area_stores(AddressSpaceId::new(1), &[store(in_mbox, &[0; 4])]);
    hypervisor_store(&mut rt, stat, &u64::MAX.to_be_bytes());
    assert_eq!(load(&rt, stat), Some(after_clear), "the mailbox is empty");

    // [CBE-Handbook p:279 s:9.8.1] The interrupt comes when the number of messages drops from 1 to 0.
    send(&mut rt);
    assert_eq!(load(&rt, stat), Some(class_2), "the bit stays set");
    // [CBEA p:273 s:21.7] A 0 leaves its status bit.
    hypervisor_store(&mut rt, stat, &(!class_2).to_be_bytes());
    assert_eq!(load(&rt, stat), Some(class_2), "a store that clears others");
    hypervisor_store(&mut rt, INT_STAT_OFFSETS[1], &u64::MAX.to_be_bytes());
    assert_eq!(load(&rt, stat), Some(class_2), "a clear of class 1");
    hypervisor_store(&mut rt, stat, &class_2.to_be_bytes());
    assert_eq!(statuses(&rt), [Some(0); 3]);
    for _ in 1..SPU_IN_MBOX_DEPTH {
        send(&mut rt);
    }
    assert_eq!(statuses(&rt), [Some(0); 3], "a full mailbox");
}

#[test]
fn the_mailbox_bit_comes_back_after_a_clear_until_a_load_takes_the_message() {
    /// The mailbox bit [CBEA p:276 s:21.7.3].
    const M: u64 = 0x1;
    /// The mailbox threshold bit [CBEA p:276 s:21.7.3].
    const B: u64 = 0x10;
    let stat = INT_STAT_OFFSETS[2];
    let mut rt = Runtime::new(
        GuestMemory::from_regions(vec![]).unwrap(),
        Budget::new(1),
        1,
    );
    open_spu_that_wrote(&mut rt, Some(7));
    assert_eq!(load(&rt, stat), Some(B | M));
    // [CBEA p:268 s:21.5.3] The bit is set whenever the mailbox holds a message.
    hypervisor_store(&mut rt, stat, &M.to_be_bytes());
    assert_eq!(load(&rt, stat), Some(B | M), "the message waits");

    let interrupt = (LOGICAL_SPE_PRIV2_OFFSET + SPU_OUT_INTR_MBOX_OFFSET, 8);
    let message = LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_OUT_MBOX_OFFSET);
    // The second load gets the taken message again, so the window keeps it.
    // The last load has no word, and a run stops before its commit.
    //
    // Facts: `lv2.raw_spu.puint_empty_read`.
    let window = ByteRange::new(GuestAddr::new(AT.area + interrupt.0), interrupt.1).unwrap();
    for ((offset, len), logged) in [(interrupt, 0), (interrupt, 0), ((message, 4), 1)] {
        let take = Effect::SharedReadIntent {
            range: ByteRange::new(GuestAddr::new(AT.area + offset), len).unwrap(),
            source: UnitId::new(0),
        };
        rt.route_spu_area_stores(AddressSpaceId::BOOT, &[take]);
        assert_eq!(load(&rt, stat), Some(B | M), "a load clears no bit");
        let site = "runtime.spu_area_mailbox_load_refused";
        assert_eq!(rt.lv2_host.invariant_break_site_count(site), logged);
        let shown = rt.memory.read(window).unwrap();
        assert_eq!(shown[..], 7_u64.to_be_bytes(), "{offset:#x}");
    }
    hypervisor_store(&mut rt, stat, &M.to_be_bytes());
    assert_eq!(load(&rt, stat), Some(B));
}

#[test]
fn a_whole_store_replaces_mfc_dsisr_whose_bits_hold_class_1_mf_and_partial_or_dar_stores_log() {
    /// Each bit that lv1's clear of class 1 can store
    /// [OFW-4.93 lv1 a:0x2FA328-0x2FA358].
    const ALL: u64 = 0x4E40_0000;
    /// [CBEA p:220 s:15.5] S.
    const PUT: u64 = 0x0200_0000;
    /// [CBEA p:275 s:21.7.2] MF of the class 1 status.
    const MF: u64 = 0x2;
    let class_1 = INT_STAT_OFFSETS[1];
    let mut rt = runtime();
    let [class_0, _, class_2] = statuses(&rt);
    let dar = Some(0x80);
    rt.spu_areas.0.get_mut(&SPU).unwrap().mfc_dar = dar;
    rt.project_spu_area(SPU);
    // The store, then MFC_DSISR, the class 1 status and the number of
    // logged stores after it. No store of lv1 that the model covers goes to
    // MFC_DAR, so the runtime logs such a store and keeps the word.
    //
    // [CBEA p:266 s:21.5.2] A bit of MFC_DSISR that is 1 sets MF. A clear of MF holds only after MFC_DSISR is 0.
    let rows = [
        (class_1, &[0xFF; 16][..], 0, 0, 1),
        (INT_STAT_OFFSETS[2] + 4, &[0xFF; 4], 0, 0, 2),
        (MFC_DSISR_OFFSET, &ALL.to_be_bytes(), ALL, MF, 2),
        (MFC_DSISR_OFFSET, &PUT.to_be_bytes(), PUT, MF, 2),
        (MFC_DSISR_OFFSET, &[0; 4], PUT, MF, 3),
        (MFC_DSISR_OFFSET + 4, &[0xFF; 4], PUT, MF, 4),
        (class_1, &MF.to_be_bytes(), PUT, MF, 4),
        (MFC_DSISR_OFFSET, &[0; 8], 0, MF, 4),
        (class_1, &MF.to_be_bytes(), 0, 0, 4),
        (MFC_DAR_OFFSET, &ALL.to_be_bytes(), 0, 0, 5),
    ];
    for (row, (offset, bytes, dsisr, status, logged)) in rows.into_iter().enumerate() {
        hypervisor_store(&mut rt, offset, bytes);
        let words = [class_0, Some(status), class_2];
        assert_eq!(statuses(&rt), words, "row {row}");
        assert_eq!(load(&rt, MFC_DSISR_OFFSET), Some(dsisr), "row {row}");
        assert_eq!(load(&rt, MFC_DAR_OFFSET), dar, "row {row}");
        let site = "runtime.spu_privilege_1_store_refused";
        assert_eq!(
            rt.lv2_host.invariant_break_site_count(site),
            logged,
            "row {row}"
        );
    }
}

#[test]
fn a_take_back_keeps_mfc_dar_and_clears_the_status_before_mfc_dsisr_and_an_enable_clears_the_slb() {
    const EA: u64 = 0xC000_0000;
    /// [CBEA p:275 s:21.7.2] MF of the class 1 status.
    const MF: u64 = 0x2;
    let mut rt = runtime();
    construct_space(&mut rt);
    let threshold = Some(console_words()[1]);
    // The translator of the runtime gives the segment fault for each
    // address, so that fault shows that the search ran.
    let searched = MfcTranslationError::Segment { ea: EA };
    let two_entries = MfcTranslationError::Unmodelled {
        ea: EA,
        what: "two valid SLB entries hold the segment",
    };
    // lv1 clears the status registers before MFC_DSISR, and a bit of
    // MFC_DSISR sets MF again [CBEA p:267 s:21.5.2].
    // Facts: `hw.spu.area_reset.take_back_interrupt_status`,
    // `hw.spu.area_reset.take_back_data_address`,
    // `hw.spu.area_reset.take_back_slb`, `hw.spu.area_enable.slb_reset`.
    let rows = [
        ("an SPE holds the SPU", enabled(40), 0, searched),
        (
            "lv1 took it back",
            vec![SpeChange::Destructed(40)],
            MF,
            two_entries,
        ),
        ("a later SPE holds it", enabled(41), MF, searched),
    ];
    for (state, changes, class_1, translation) in rows {
        for change in changes {
            rt.hypervisor.apply_change_unchecked(change.into());
        }
        // The next commit with an area sees the change.
        rt.route_spu_area_stores(AddressSpaceId::BOOT, &[]);
        let words = [Some(0), Some(class_1), threshold];
        assert_eq!(statuses(&rt), words, "{state}");
        assert_eq!(load(&rt, MFC_DSISR_OFFSET), Some(0), "{state}");
        // The test sets MFC_DAR only after the checks of the first row.
        let dar = (class_1 != 0).then_some(EA);
        assert_eq!(load(&rt, MFC_DAR_OFFSET), dar, "{state}");
        let given = rt.translate_spu_mfc_address(SPU, EA, MfcAccess::Get);
        assert_eq!(given, Err(translation), "{state}");
        if class_1 == 0 {
            hypervisor_store(&mut rt, MFC_DSISR_OFFSET, &[0xFF; 8]);
            let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
            area.mfc_dar = Some(EA);
            // SE of class 0 [CBEA p:274 s:21.7.1] and S of class 2
            // [CBEA p:276 s:21.7.3], which the take-back clears.
            area.interrupts.0[0] |= 0x4;
            area.interrupts.0[2] |= 0x2;
            for entry in &mut area.slb.entries[..2] {
                entry.esid = EA | cellgov_ps3_abi::hw::ppu_supervisor::SLB_VALID;
            }
        }
    }
}
