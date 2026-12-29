//! The registers of a physical SPU and the shadow page storage, for the
//! tests of the calls that reach the SPU of an enabled type 0 SPE.

use super::{id_checks, shadow_storage, EnabledSpe, SpeChange};
use crate::request::HypercallRequest;
use crate::{HypercallAnswer, Hypervisor, UnsourcedWrite};
use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};

/// The physical SPU of each test, and the real address of its area.
const SPU: u64 = 3;
const AREA: u64 = 0x200_0008_0000;

/// The real address of the privilege 1 area of the physical SPU.
pub(super) const PRIVILEGE_1: u64 = 0x200_0040_2000;

/// The type 0 SPE that holds the physical SPU.
pub(super) fn spe() -> u64 {
    id_checks::type_0_calls()[1].id
}

/// Gives `hv` each type 0 SPE of the 4.93 kernel's boot, and the SPE
/// [`spe`] the physical SPU.
pub(super) fn enable_spe(hv: &mut Hypervisor) {
    id_checks::hold_type_0_spes(hv);
    let on_spu = EnabledSpe {
        spe: spe(),
        spu: SPU,
    };
    hv.apply_change_unchecked(SpeChange::Enabled(on_spu).into());
}

/// The real address of the shadow page of [`spe`] in `hv`.
pub(super) fn shadow_page(hv: &Hypervisor) -> u64 {
    let spes = hv.groups().spe().spes();
    spes.spe(spe()).expect("the SPE").shadow_real
}

/// The registers of [`registers_with_messages`], with an empty outbound
/// interrupt mailbox.
pub(super) fn registers(class: u64, status: u64, free: u8) -> Vec<Region> {
    registers_with_messages(class, status, free, 0)
}

/// The interrupt status registers of the SPU, `MFC_DSISR` with 0, and
/// `SPU_Mbox_Stat` with `free` free inbound entries and `messages` messages
/// in the outbound interrupt mailbox.
///
/// The register of `class` holds `status`, and each other one holds the
/// complement of `status`.
pub(super) fn registers_with_messages(
    class: u64,
    status: u64,
    free: u8,
    messages: u8,
) -> Vec<Region> {
    let region = |base, size| Region::new(base, size, "registers", PageSize::Page4K);
    let mut mem = storage(vec![
        region(AREA + 0x4_4014, 4),
        region(PRIVILEGE_1 + 0x140, 24),
        region(PRIVILEGE_1 + 0x610, 8),
    ]);
    let mut write = |at, bytes: &[u8]| {
        let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).unwrap();
        mem.apply_commit(range, bytes).unwrap();
    };
    // [CBEA p:100 s:8.6.3] The last byte counts the messages in the other outbound mailbox.
    // [CBEA p:268 s:21.5.3] That mailbox sets no class 2 status bit.
    write(AREA + 0x4_4014, &[0, messages, free, 1]);
    for other in 0..3 {
        let word = if other == class { status } else { !status };
        write(PRIVILEGE_1 + 0x140 + 8 * other, &word.to_be_bytes());
    }
    mem.regions().cloned().collect()
}

pub(super) fn storage(regions: Vec<Region>) -> GuestMemory {
    GuestMemory::from_regions(regions).unwrap()
}

/// `regions` and the storage of the shadow pages.
pub(super) fn with_shadow(mut regions: Vec<Region>) -> Vec<Region> {
    regions.push(shadow_storage());
    regions
}

/// The fault registers that lv1 copies with one interrupt status.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct FaultCopies {
    /// The word of `MFC_DSISR`, or `None` when lv1 does not copy it.
    pub(super) cause: Option<u64>,
    /// The offsets of the copies whose words no source gives.
    pub(super) unsourced: &'static [u64],
}

impl FaultCopies {
    /// The copies for a class 1 status that names no fault.
    pub(super) const CLASS_1: Self = Self {
        cause: None,
        unsourced: &[0x800, 0x620],
    };

    /// Adds these copies and then the one of `status` of `class` to `answer`,
    /// the answer of `r`, for the shadow page at `shadow`.
    pub(super) fn push(
        self,
        answer: &mut HypercallAnswer,
        r: &HypercallRequest,
        shadow: u64,
        (class, status): (u64, u64),
    ) {
        if let Some(cause) = self.cause {
            answer.effects.push(write(r, shadow + 0x610, cause));
        }
        for &offset in self.unsourced {
            // [CBEA p:293 s:A.2] The offset of MFC_DAR in the privilege 1 area.
            // [CBEA p:294 s:A.2] The offsets of the other three registers.
            let what = match offset {
                0x620 => "a copy of MFC_DAR",
                0x800 => "a copy of MFC_DSIPR",
                0x810 => "a copy of MFC_LSCRR",
                0xC00 => "a copy of MFC_CER",
                _ => panic!("no fault register at {offset:#x}"),
            };
            answer.unsourced.push(UnsourcedWrite {
                range: ByteRange::new(GuestAddr::new(shadow + offset), 8).unwrap(),
                what,
            });
        }
        let copy = write(r, shadow + 0x140 + 8 * class, status);
        answer.effects.push(copy);
    }
}

/// Stores `cause` in the `MFC_DSISR` of the SPU in `storage`.
pub(super) fn set_cause(storage: &mut GuestMemory, cause: u64) {
    let range = ByteRange::new(GuestAddr::new(PRIVILEGE_1 + 0x610), 8).unwrap();
    storage.apply_commit(range, &cause.to_be_bytes()).unwrap();
}

/// The write of the doubleword `word` at `at` in the answer of `r`.
pub(super) fn write(r: &HypercallRequest, at: u64, word: u64) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(at), 8).unwrap(),
        bytes: WritePayload::new(word.to_be_bytes().to_vec()),
        source: r.unit,
        source_time: r.tick,
    }
}
