//! Hypercall 11, `configure_irq_state_bitmap`, and the interrupt state
//! bitmaps that the hypervisor keeps for the partition's logical PPE
//! threads.
//!
//! r4 names the hardware thread whose bitmap the call registers. lv1
//! does not compare it with the calling thread, so the handler does not
//! read [`HypercallRequest::thread`]. The call of the second hardware
//! thread passes r4 = 1, and the hypervisor keeps that bitmap under its
//! own [`IrqStateBitmapKey`].
//!
//! lv1 sets a bit in a registered bitmap for an interrupt on a plug
//! connected to the thread; see [`cellgov_ps3_abi::lv1::interrupt`].
//! lv1 keeps that bit in the status shadow of the thread's lv1 context
//! too, and copies the shadow to each bitmap that the thread registers.
//! So the hypervisor keeps each thread's shadow beside its bitmap.

use std::collections::BTreeMap;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::CONFIGURE_IRQ_STATE_BITMAP;
use cellgov_ps3_abi::lv1::interrupt::{
    irq_state_bitmap_handler, region_lookup_base, IRQ_MASK_OFFSET, IRQ_STATE_BITMAP_ALIGN,
    IRQ_STATE_BITMAP_ALIGNMENT_R3, IRQ_STATE_BITMAP_BYTES, IRQ_STATE_BITMAP_NOT_REGISTERED_R3,
    IRQ_STATE_BITMAP_NO_REGION_R3, IRQ_STATE_BITMAP_PPE_ID_R3, IRQ_STATE_BITMAP_REGION_R3,
    IRQ_STATE_BITMAP_THREAD_R3, IRQ_STATUS_BYTES, THREADS_PER_LOGICAL_PPE,
};
use cellgov_ps3_abi::lv1::irq_plug::plug_status_bit;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_time::GuestTicks;

use super::mask_history::{MaskHistory, MaskStore};
use super::{
    held_back, InterruptChange, IRQ_STATE_BITMAP_SOURCE, IRQ_STATE_BITMAP_STORAGE_SOURCE,
    IRQ_STATUS_SHADOW_SOURCE,
};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::memory::region::{self as memory, MemoryState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CONFIGURE_IRQ_STATE_BITMAP,
    name: "configure_irq_state_bitmap",
    cost: None,
    handler: |request, input| {
        let given = configure_bitmap(
            request,
            input.firmware,
            input.groups.interrupt().bitmaps(),
            input.groups.memory().regions(),
            input.storage,
        );
        match &given {
            HypercallDisposition::Answered(answer) if !answer.changes.is_empty() => {
                held_back::bitmap_registration(request, input).unwrap_or(given)
            }
            _ => given,
        }
    },
}];

/// A logical PPE thread: the key of its bitmap and of its plugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IrqStateBitmapKey {
    /// The logical PPE id, from r3.
    pub ppe_id: u64,
    /// The hardware thread of that PPE, from r4.
    pub thread: u8,
}

/// One bitmap that a call registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrqStateBitmapRegistration {
    /// The thread that the bitmap belongs to.
    pub key: IrqStateBitmapKey,
    /// The bitmap's logical partition address, from r5.
    pub lpar_address: u64,
}

/// Fields 1 to 3: the logical PPE id, the thread and the address.
impl LaneValue for IrqStateBitmapRegistration {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.key.ppe_id);
        lanes.lane(2, 0, u64::from(self.key.thread));
        lanes.lane(3, 0, self.lpar_address);
    }
}

/// The storage of a bitmap in a region that `allocate_memory` created.
///
/// A bitmap in the real mode region has no such storage: its real address
/// is its logical partition address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrqStateBitmapStorage {
    /// The thread that the bitmap belongs to.
    pub key: IrqStateBitmapKey,
    /// The bitmap's real address in CellGov's storage.
    pub real_address: u64,
}

/// Fields 1 to 3: the logical PPE id, the thread and the real address.
impl LaneValue for IrqStateBitmapStorage {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.key.ppe_id);
        lanes.lane(2, 0, u64::from(self.key.thread));
        lanes.lane(3, 0, self.real_address);
    }
}

/// The number of doublewords in a thread's status shadow.
pub const SHADOW_DOUBLEWORDS: usize = (IRQ_STATUS_BYTES / 8) as usize;

// The status doubleword of every u8 plug indexes a shadow doubleword.
const _: () = assert!(plug_status_bit(u8::MAX).0 < SHADOW_DOUBLEWORDS as u64);

/// One doubleword of a thread's status shadow, as a call leaves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusShadowWrite {
    /// The thread that the shadow belongs to.
    pub key: IrqStateBitmapKey,
    /// The doubleword, below [`SHADOW_DOUBLEWORDS`].
    pub index: u8,
    /// The doubleword's new value.
    pub value: u64,
}

/// One thread's status shadow.
///
/// Fields 1 and 2 are the logical PPE id and the thread. Fields 3 to 6
/// are the shadow doublewords, in order.
struct StatusShadow {
    key: IrqStateBitmapKey,
    doublewords: [u64; SHADOW_DOUBLEWORDS],
}

impl LaneValue for StatusShadow {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.key.ppe_id);
        lanes.lane(2, 0, u64::from(self.key.thread));
        for (field, &doubleword) in (3u8..).zip(&self.doublewords) {
            lanes.lane(field, 0, doubleword);
        }
    }
}

/// The bitmap that each logical PPE thread registered, the status shadow of
/// each thread, and the history of the mask doublewords.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IrqStateBitmapState {
    bitmaps: BTreeMap<IrqStateBitmapKey, u64>,
    /// The real address of each bitmap in a region that `allocate_memory`
    /// created.
    storage: BTreeMap<IrqStateBitmapKey, u64>,
    /// Each shadow with a set bit. A thread that is not here has a shadow
    /// of 0, as lv1's context constructor sets it
    /// [OFW-4.93 lv1 a:0x2C3F78-0x2C3F84].
    shadows: BTreeMap<IrqStateBitmapKey, [u64; SHADOW_DOUBLEWORDS]>,
    masks: MaskHistory,
}

impl IrqStateBitmapState {
    /// The history of the mask doublewords that lv1 reads.
    pub fn mask_history(&self) -> &MaskHistory {
        &self.masks
    }

    /// Keeps a store to a mask doubleword; see [`MaskHistory`].
    pub(super) fn keep_mask_store(&mut self, store: MaskStore) {
        self.masks.keep(store);
    }

    /// Makes each mask store up to `tick` visible to a reader.
    pub(super) fn reach_masks(&mut self, tick: GuestTicks) {
        self.masks.reach(tick);
    }

    /// The real address of each mask doubleword of the registered bitmaps.
    pub(super) fn mask_doublewords(&self) -> impl Iterator<Item = u64> + '_ {
        let bitmaps = self.bitmaps.keys().filter_map(|&key| self.bitmap(key));
        bitmaps.flat_map(|bitmap| {
            let offsets = (0..IRQ_STATUS_BYTES).step_by(size_of::<u64>());
            offsets.filter_map(move |offset| bitmap.checked_add(IRQ_MASK_OFFSET + offset))
        })
    }

    /// The logical partition address of each registered bitmap, by its
    /// thread.
    pub fn bitmaps(&self) -> &BTreeMap<IrqStateBitmapKey, u64> {
        &self.bitmaps
    }

    /// The real address of the bitmap of the thread `key`, or `None` when
    /// the thread registered none.
    pub fn bitmap(&self, key: IrqStateBitmapKey) -> Option<u64> {
        self.storage
            .get(&key)
            .or_else(|| self.bitmaps.get(&key))
            .copied()
    }

    /// Keeps `registration`. It replaces an earlier bitmap of its thread,
    /// and drops the real address of that bitmap.
    ///
    /// For a bitmap in an allocated region, call [`Self::store`] next.
    pub(crate) fn register(&mut self, registration: IrqStateBitmapRegistration) {
        self.bitmaps
            .insert(registration.key, registration.lpar_address);
        self.storage.remove(&registration.key);
    }

    /// Keeps the real address of the bitmap that its thread registered in
    /// an allocated region.
    pub(crate) fn store(&mut self, storage: IrqStateBitmapStorage) {
        self.storage.insert(storage.key, storage.real_address);
    }

    /// Whether a thread of the logical PPE `ppe_id` holds a bitmap.
    fn holds_any(&self, ppe_id: u64) -> bool {
        self.bitmaps.keys().any(|key| key.ppe_id == ppe_id)
    }

    /// The status shadow of the thread `key`.
    pub fn shadow(&self, key: IrqStateBitmapKey) -> [u64; SHADOW_DOUBLEWORDS] {
        self.shadows.get(&key).copied().unwrap_or_default()
    }

    /// Keeps `write` in its thread's shadow. A doubleword index at or past
    /// [`SHADOW_DOUBLEWORDS`] changes nothing.
    pub(crate) fn write_shadow(&mut self, write: StatusShadowWrite) {
        let mut shadow = self.shadow(write.key);
        let Some(doubleword) = shadow.get_mut(usize::from(write.index)) else {
            return;
        };
        *doubleword = write.value;
        if shadow == [0; SHADOW_DOUBLEWORDS] {
            self.shadows.remove(&write.key);
        } else {
            self.shadows.insert(write.key, shadow);
        }
    }

    /// The sync-state terms of the bitmaps, the shadows and the mask history.
    ///
    /// The objects are of these lane sources:
    /// - each bitmap is one object of `IRQ_STATE_BITMAP_SOURCE`;
    /// - the real address of each bitmap in an allocated region is one
    ///   object of `IRQ_STATE_BITMAP_STORAGE_SOURCE`;
    /// - each shadow with a set bit is one object of
    ///   `IRQ_STATUS_SHADOW_SOURCE`;
    /// - each doubleword of the mask history is one object of
    ///   `MASK_HISTORY_SOURCE`.
    ///
    /// Each object's key is its index in key order. A state with none of these
    /// objects adds no term.
    pub fn sync_term(&self) -> u128 {
        let bitmaps =
            (0u64..)
                .zip(&self.bitmaps)
                .fold(0u128, |sum, (index, (&key, &lpar_address))| {
                    let registration = IrqStateBitmapRegistration { key, lpar_address };
                    sum.wrapping_add(lanes::value_term(
                        IRQ_STATE_BITMAP_SOURCE,
                        index,
                        &registration,
                    ))
                });
        let storage =
            (0u64..)
                .zip(&self.storage)
                .fold(bitmaps, |sum, (index, (&key, &real_address))| {
                    sum.wrapping_add(lanes::value_term(
                        IRQ_STATE_BITMAP_STORAGE_SOURCE,
                        index,
                        &IrqStateBitmapStorage { key, real_address },
                    ))
                });
        (0u64..)
            .zip(&self.shadows)
            .fold(storage, |sum, (index, (&key, &doublewords))| {
                let shadow = StatusShadow { key, doublewords };
                sum.wrapping_add(lanes::value_term(IRQ_STATUS_SHADOW_SOURCE, index, &shadow))
            })
            .wrapping_add(self.masks.sync_term())
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The r3 of lv1's size checks for a bitmap at `offset` in a region of
/// `size` bytes, or `None` when it passes.
///
/// lv1 finds no region for an address at or past the region's end
/// [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8]. A bitmap that goes past the
/// region's end fails the region check.
fn region_size_check(offset: u64, size: u64) -> Option<u64> {
    if offset >= size {
        Some(IRQ_STATE_BITMAP_NO_REGION_R3)
    } else if size - offset < IRQ_STATE_BITMAP_BYTES {
        Some(IRQ_STATE_BITMAP_REGION_R3)
    } else {
        None
    }
}

/// Whether the bitmap at `offset` in a region is in one page of
/// 2^`page_size_exp` bytes.
fn in_one_page(offset: u64, page_size_exp: u8) -> bool {
    let page = |byte: u64| byte.checked_shr(u32::from(page_size_exp)).unwrap_or(0);
    page(offset) == page(offset + (IRQ_STATE_BITMAP_BYTES - 1))
}

/// Hypercall 11: registers the bitmap at r5 for thread r4 of the logical PPE r3.
///
/// The answer clears r4 to r10 and writes the thread's status shadow to
/// the bitmap's status doublewords, as lv1 copies it there. The answer
/// carries the registration, and the hypervisor keeps it. A second
/// registration for one thread replaces the first.
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. See [`IRQ_STATE_BITMAP_PPE_ID_R3`] for the checks and
/// their order. CellGov answers the region checks for these regions:
/// - the real mode region. The 4.93 console's boot shows that the
///   kernel's bitmap there passes the checks that read lv1's own state.
/// - each region that `allocate_memory` created with no flag. For such a
///   region, the answer also carries the bitmap's real address.
///
/// The registered handler also refuses some calls while an event is due; see
/// [`held_back::bitmap_registration`]. This function is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the logical PPE id for `firmware`;
/// - r5 is 0 and a thread of the PPE holds a bitmap, which the call
///   releases;
/// - r5 is a real mode address, and no source gives the real mode size
///   for `firmware`;
/// - r5 lies in neither kind of region;
/// - the bitmap crosses a page of an allocated region: lv1 translates the
///   first byte only, and no call shows which page follows in its memory;
/// - no storage holds the bitmap's status doublewords.
///
/// Facts: `hcall:configure_irq_state_bitmap`, `topic:lv1.uart.allocated_region`.
pub(crate) fn configure_bitmap(
    request: &HypercallRequest,
    firmware: Option<&str>,
    bitmaps: &IrqStateBitmapState,
    regions: &MemoryState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    configure_bitmap_with(
        request,
        firmware,
        bitmaps,
        regions,
        storage,
        memory::real_mode_size,
    )
}

/// The answer of [`configure_bitmap`], with `real_mode_size` as the source of the real mode size.
fn configure_bitmap_with(
    request: &HypercallRequest,
    firmware: Option<&str>,
    bitmaps: &IrqStateBitmapState,
    regions: &MemoryState,
    storage: &GuestMemory,
    real_mode_size: fn(&str) -> Option<u64>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| irq_state_bitmap_handler(fw).is_some()) else {
        return refuse(
            request,
            "an interrupt state bitmap call at a firmware whose lv1 handler is not read",
        );
    };
    let Some(logical_ppe_id) = game_os_logical_ppe_id(firmware) else {
        return refuse(
            request,
            "an interrupt state bitmap call at a firmware whose logical PPE id no source gives",
        );
    };
    let (ppe_id, thread, address) = (request.r(3), request.r(4), request.r(5));
    if ppe_id != logical_ppe_id {
        return lv1_answer(IRQ_STATE_BITMAP_PPE_ID_R3);
    }
    let Some(thread) = u8::try_from(thread)
        .ok()
        .filter(|&t| u64::from(t) < THREADS_PER_LOGICAL_PPE)
    else {
        return lv1_answer(IRQ_STATE_BITMAP_THREAD_R3);
    };
    if address == 0 {
        if bitmaps.holds_any(ppe_id) {
            return refuse(
                request,
                "the release of a registered interrupt state bitmap",
            );
        }
        return lv1_answer(IRQ_STATE_BITMAP_NOT_REGISTERED_R3);
    }
    if address % IRQ_STATE_BITMAP_ALIGN != 0 {
        return lv1_answer(IRQ_STATE_BITMAP_ALIGNMENT_R3);
    }
    let real_address = match bitmap_real_address(address, firmware, regions, real_mode_size) {
        Ok(real_address) => real_address,
        Err(Unplaced::Status(r3)) => return lv1_answer(r3),
        Err(Unplaced::Refused(what)) => return refuse(request, what),
    };
    let Some(range) = ByteRange::new(GuestAddr::new(real_address), IRQ_STATUS_BYTES)
        .filter(|range| storage.holds(range.start().raw(), range.length()))
    else {
        return refuse(
            request,
            "an interrupt state bitmap whose status doublewords CellGov holds no storage for",
        );
    };
    let key = IrqStateBitmapKey { ppe_id, thread };
    let shadow: Vec<u8> = bitmaps
        .shadow(key)
        .iter()
        .flat_map(|doubleword| doubleword.to_be_bytes())
        .collect();
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects.push(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(shadow),
        source: request.unit,
        source_time: request.tick,
    });
    answer.push_change(InterruptChange::BitmapRegistered(
        IrqStateBitmapRegistration {
            key,
            lpar_address: address,
        },
    ));
    if region_lookup_base(address) != 0 {
        answer.push_change(InterruptChange::BitmapStored(IrqStateBitmapStorage {
            key,
            real_address,
        }));
    }
    HypercallDisposition::Answered(answer)
}

/// Why a bitmap address gets no real address.
enum Unplaced {
    /// lv1 answers with this r3.
    Status(u64),
    /// The call is a refusal that names this input.
    Refused(&'static str),
}

/// The real address of the bitmap at the logical partition address
/// `address`, after the checks of the region that holds it.
fn bitmap_real_address(
    address: u64,
    firmware: &str,
    regions: &MemoryState,
    real_mode_size: fn(&str) -> Option<u64>,
) -> Result<u64, Unplaced> {
    let base = region_lookup_base(address);
    let offset = address - base;
    if base == 0 {
        let Some(rm_size) = real_mode_size(firmware) else {
            return Err(Unplaced::Refused(
                "an interrupt state bitmap at a firmware whose real mode size no source gives",
            ));
        };
        return match region_size_check(offset, rm_size) {
            Some(r3) => Err(Unplaced::Status(r3)),
            None => Ok(address),
        };
    }
    let Some(region) = regions.regions().iter().find(|r| r.lpar_address == base) else {
        return Err(Unplaced::Refused(
            "an interrupt state bitmap in neither the partition's real mode region nor a \
             region that allocate_memory created",
        ));
    };
    if let Some(r3) = region_size_check(offset, region.size) {
        return Err(Unplaced::Status(r3));
    }
    if !in_one_page(offset, region.page_size_exp) {
        return Err(Unplaced::Refused(
            "an interrupt state bitmap across two pages of an allocated region, of which lv1 \
             translates the first only",
        ));
    }
    let Some(real) = regions.storage_of(region) else {
        return Err(Unplaced::Refused(
            "an interrupt state bitmap in an allocated region that has no storage",
        ));
    };
    Ok(real + offset)
}

#[cfg(test)]
#[path = "tests/interrupt_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/interrupt_allocated_region_tests.rs"]
mod allocated_region_tests;

#[cfg(test)]
#[path = "tests/interrupt_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/interrupt_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/interrupt_real_mode_size_tests.rs"]
mod real_mode_size_tests;
