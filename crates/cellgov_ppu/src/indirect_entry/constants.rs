//! The constants that the code builds in its GPRs, LR, SRR0 and SRR1 on
//! one path or on the paths that join at a word, and the words that end
//! a path.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use cellgov_ps3_abi::hw::ppu_supervisor::{
    MSR_BIT1, MSR_IR, MSR_PR, MSR_SF, SPR_HSRR0, SPR_HSRR1, SPR_SRR0, SPR_SRR1,
};
use cellgov_ps3_abi::lv1::dispatch::{HRFID_EARLY_LR, HRFID_LR};

use super::cells::{
    cell_writes, computed_cells, read_cells, vector_write, CellMarks, CellWrite, Cells,
};
use super::lost::{join_origins, LostGprs, Origins};
use super::msr_bits::{MsrBits, MsrValues};
use super::real_mode::{fetch_address, MsrWord, Switch};
use super::slot_set::Slot;
use super::srr_restore::SrrRestore;
use super::stack_access::{Load, SLOT_REACH};
use super::stack_ref::{Place, StackRefs};
use super::toc::{FunctionToc, WordToc};
use crate::caller_census::{surely_written_gprs, written_gprs};
use crate::instruction::{spr_number, PpuInstruction};
use crate::local_cfg::falls_through;

/// The constants that a register can hold on the paths to a word.
///
/// A register holds more than one constant only in these cases:
/// - a path builds it from r2 on a word where r2 holds more than one: a
///   word that functions with two different TOCs reach, or a word whose
///   TOC differs from the constant that the path leaves in r2;
/// - paths that bring different constants join at a branch target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    /// One constant.
    One(u64),
    /// The constants, in ascending order, when there are none or two or
    /// more.
    Many(Rc<[u64]>),
}

impl Value {
    /// The value that holds each constant of `values`.
    ///
    /// A value from an empty `values` holds no constant.
    pub(super) fn sorted(mut values: Vec<u64>) -> Self {
        values.sort_unstable();
        values.dedup();
        match *values.as_slice() {
            [one] => Self::One(one),
            _ => Self::Many(values.into()),
        }
    }

    /// The constants, in ascending order.
    pub(super) fn constants(&self) -> &[u64] {
        match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Many(many) => many,
        }
    }

    /// The value that holds `step` of each constant.
    pub(super) fn map(&self, step: impl Fn(u64) -> u64) -> Self {
        match self {
            Self::One(one) => Self::One(step(*one)),
            Self::Many(many) => Self::sorted(many.iter().map(|&constant| step(constant)).collect()),
        }
    }

    /// The value that holds each constant of `self` and of `other`.
    pub(super) fn union(self, other: &Self) -> Self {
        if self.holds_all(other) {
            self
        } else if other.holds_all(&self) {
            other.clone()
        } else {
            Self::sorted([self.constants(), other.constants()].concat())
        }
    }

    /// Whether `self` holds each constant of `other`.
    pub(super) fn holds_all(&self, other: &Self) -> bool {
        if let (Self::Many(one), Self::Many(two)) = (self, other) {
            if Rc::ptr_eq(one, two) {
                return true;
            }
        }
        other
            .constants()
            .iter()
            .all(|constant| self.constants().binary_search(constant).is_ok())
    }
}

/// The constants that the code builds in its GPRs, LR, SRR0 and SRR1 on
/// one path, or on the paths that join at a word.
///
/// A register that can also hold a constant that the scan dropped is
/// lost. Its mark holds the origins of the dropped constants. A word
/// that the scan does not follow can make a GPR lost in these ways:
/// - it computes the GPR from a lost GPR;
/// - it moves a lost GPR through CR or an SPR;
/// - it moves CR into the GPR after a vector compare set CR6 from a VR
///   that took bits of a lost GPR;
/// - it computes the GPR from XER\[CA\], or moves CR or XER into the GPR,
///   after a word set that bit or a CR field from a lost GPR.
///
/// The mark of such a GPR can hold any value that a word computed from a
/// dropped constant.
///
/// An LR that the scan does not know holds the return point of a call,
/// because the bound takes each such `bclr` to return there. A routine can
/// also step a copy of that LR and return to the result, past the return
/// point. An arithmetic, logical or rotate word, or the address update of
/// a load or a store, can compute a GPR from such a copy. That GPR is
/// lost, unless the word copies the value unchanged. A GPR that such a
/// word computes from a lost GPR of this kind is also lost. A copy keeps
/// its mark through a stack slot at a constant offset from r1, which a
/// word reaches through r1 or through a GPR that holds r1 plus a
/// constant. The usual save and restore of LR stays a plain copy of the
/// return point.
#[derive(Debug, Default)]
pub(super) struct Constants {
    pub(super) gprs: [Option<Value>; 32],
    /// The constants in LR, by the address of the word that wrote each
    /// one.
    pub(super) lr: BTreeMap<u64, Value>,
    srr0: Option<Value>,
    srr1: Option<Value>,
    /// The lost and unheld marks of the registers on this path.
    pub(super) marks: Marks,
    /// The MSR bits that the scan knows in each GPR and in SRR1 on this
    /// path.
    msr: MsrValues,
    /// The bits of each GPR, SRR0 and SRR1 that hold the interrupted
    /// context on this path.
    srr_restore: SrrRestore,
}

/// The lost and unheld marks of the registers, which a join word takes
/// from each path that reaches it.
///
/// A new mark is a field of this type, so [`Self::join`] joins it and a
/// join word enters it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// The origins of each lost GPR.
    pub(super) lost_gprs: LostGprs,
    /// The origins of LR when it is lost.
    pub(super) lr_lost: Option<Origins>,
    /// Whether LR can also hold a value that the scan does not know, when
    /// [`Constants::lr`] holds a constant.
    pub(super) lr_unknown: bool,
    /// The GPRs that hold an unstepped copy of an LR that the scan does not
    /// know, as a mask with bit `n` set for GPR `n`.
    pub(super) lr_copies: u32,
    /// The GPRs that hold a stepped copy of an LR that the scan does not
    /// know, as a mask with bit `n` set for GPR `n`.
    ///
    /// A stepped copy is a value that a word computes from such a copy,
    /// other than an unchanged copy. Each of these GPRs is lost.
    pub(super) lr_stepped: u32,
    /// The GPRs that can also hold, on a path, a value for which the scan
    /// keeps no constant and no lost mark.
    ///
    /// The mask has bit `n` set for GPR `n`. A GPR with no constant and no
    /// mark holds such a value, whatever its bit. A copy or a step of the
    /// GPR keeps its bit. Such a value can be a dropped constant that a
    /// word the scan does not follow stepped. So the lost mark of such a
    /// GPR keeps no single step, as [`Constants::forget_unheld_steps`]
    /// gives it.
    ///
    /// A join or an indirect entry brings such a value beside the
    /// constants and the mark of a GPR. These can also leave one in a GPR:
    /// - the routine of a call;
    /// - an `sc`;
    /// - a word that can write a GPR and that the scan does not follow.
    pub(super) unheld: u32,
    /// The stack slots at a constant offset from r1 that can hold a byte of
    /// an unstepped copy of an LR that the scan does not know.
    ///
    /// A store of a GPR of [`Self::lr_copies`] puts its slot here. A load
    /// of a doubleword slot of this set gives a copy when no other slot of
    /// either set holds one of its bytes. A load of any other byte of a
    /// slot of this set gives a stepped copy.
    pub(super) lr_copy_slots: BTreeSet<Slot>,
    /// The stack slots at a constant offset from r1 that can hold a byte of
    /// a stepped copy of an LR that the scan does not know.
    ///
    /// A store of a GPR of [`Self::lr_stepped`] puts its slot here. A load
    /// of any byte of a slot of this set gives a stepped copy.
    pub(super) lr_stepped_slots: BTreeSet<Slot>,
    /// The GPRs and the stack doublewords that can hold an address in the
    /// stack, which place a load or a store of a slot of
    /// [`Self::lr_copy_slots`] or [`Self::lr_stepped_slots`] through another
    /// base than r1.
    pub(super) stack: StackRefs,
    /// Whether LR can also hold, on a path, a value for which the scan
    /// keeps no constant and no lost mark.
    pub(super) lr_unheld: bool,
    /// The origins of SRR0 when it is lost.
    pub(super) srr0_lost: Option<Origins>,
    /// The origins of SRR1 when it is lost.
    pub(super) srr1_lost: Option<Origins>,
    /// The origins of HSRR0 when an `mtspr` put a lost GPR into it.
    hsrr0_lost: Option<Origins>,
    /// The origins of HSRR1 when an `mtspr` put a lost GPR into it.
    hsrr1_lost: Option<Origins>,
    /// The origins of a lost value that a word put into a cell of CR, XER,
    /// an SPR that [`spr_move`] names, or the VRs.
    ///
    /// These words put such a value there:
    /// - a move of a lost GPR into one of these registers;
    /// - a word that sets a bit of XER or a CR field from a lost GPR or
    ///   from a cell that holds a mark;
    /// - a vector word that places bits of its EA into a VR, when a GPR of
    ///   the EA is lost.
    ///
    /// A move out takes the marks of the cells that it reads, and a word
    /// that adds XER\[CA\] into its result takes the mark of that cell.
    pub(super) cells: CellMarks,
}

impl Marks {
    /// Joins the marks that `path` brings into `self`, and returns whether
    /// `self` changed.
    ///
    /// A GPR or an LR for which `path` keeps no constant and no lost mark
    /// joins as unheld. An LR for which `path` keeps no constant joins as
    /// unknown.
    pub(super) fn join(&mut self, path: &Constants) -> bool {
        let Self {
            lost_gprs,
            lr_lost,
            lr_unknown,
            lr_copies,
            lr_stepped,
            unheld,
            lr_copy_slots,
            lr_stepped_slots,
            stack,
            lr_unheld,
            srr0_lost,
            srr1_lost,
            hsrr0_lost,
            hsrr1_lost,
            cells,
        } = self;
        let brought = &path.marks;
        let flags = (
            *lr_unknown || brought.lr_unknown || path.lr.is_empty(),
            *lr_copies | brought.lr_copies,
            *lr_stepped | brought.lr_stepped,
            *unheld | path.unheld_gprs(),
            *lr_unheld || path.lr_is_unheld(),
        );
        let mut changed = flags != (*lr_unknown, *lr_copies, *lr_stepped, *unheld, *lr_unheld);
        (*lr_unknown, *lr_copies, *lr_stepped, *unheld, *lr_unheld) = flags;
        let slot_sets = [
            (lr_copy_slots, &brought.lr_copy_slots),
            (lr_stepped_slots, &brought.lr_stepped_slots),
        ];
        for (own, mark) in slot_sets {
            let slots = own.len();
            own.extend(mark.iter().copied());
            changed |= own.len() != slots;
        }
        changed |= stack.join_path(&brought.stack);
        changed |= lost_gprs.join(&brought.lost_gprs);
        changed |= join_origins(lr_lost, brought.lr_lost.as_ref());
        let srrs = [srr0_lost, srr1_lost, hsrr0_lost, hsrr1_lost];
        for (own, mark) in srrs.into_iter().zip(path.srr_marks()) {
            changed |= join_origins(own, mark);
        }
        changed |= cells.join(&brought.cells);
        changed
    }
}

impl Constants {
    /// Steps over the word `raw` at `address`, and returns the constants
    /// it writes into a GPR.
    ///
    /// A word that does not fall through ends the path, so the step
    /// forgets every constant.
    ///
    /// The step takes the marks that the word writes into [`Marks::cells`]
    /// from the GPRs and the cells before the word.
    pub(super) fn step(&mut self, address: u64, raw: u32) -> Option<Value> {
        let Ok(decoded) = crate::decode::decode(raw) else {
            // The interrupt that the word causes sets SRR0 and SRR1.
            *self = Self::default();
            self.srr_restore = SrrRestore::forgotten();
            return None;
        };
        let lr_copy = self.lr_copy_write(&decoded);
        self.step_lr_copy_slots(&decoded);
        let gprs = &self.gprs;
        let constant = |gpr: u8| match gprs.get(usize::from(gpr)) {
            Some(Some(Value::One(one))) => Some(*one),
            _ => None,
        };
        self.msr
            .step(raw, &decoded, constant, written_gprs(&decoded));
        self.srr_restore
            .step(raw, &decoded, constant, written_gprs(&decoded));
        let [first, second, third] = cell_writes(&decoded, spr_move(&decoded));
        let written = [first, second, third, vector_write(&decoded)].map(|write| {
            let origins = self.cell_write_lost(&write);
            (write, origins)
        });
        let value = self.step_decoded(address, decoded);
        self.after_lr_copy_write(&decoded, lr_copy);
        for (write, origins) in &written {
            self.marks.cells.write(write, origins.as_ref());
        }
        self.forget_unheld_steps();
        value
    }

    /// The origins of the value that `write` puts into its cells: those of
    /// its lost source GPRs, stepped, and the marks of its source cells.
    fn cell_write_lost(&self, write: &CellWrite) -> Option<Origins> {
        let mut origins = self.sources_lost(write.gprs);
        join_origins(&mut origins, self.marks.cells.read(write.from).as_ref());
        origins
    }

    /// Makes the lost mark of each GPR in [`Marks::unheld`], and of LR when
    /// [`Self::lr_is_unheld`] holds, keep no single step.
    ///
    /// [`Origins::without_one_step`] gives the new mark.
    fn forget_unheld_steps(&mut self) {
        self.marks.lost_gprs.forget_steps(self.marks.unheld);
        if self.lr_is_unheld() {
            if let Some(origins) = &mut self.marks.lr_lost {
                *origins = origins.without_one_step();
            }
        }
    }

    /// Steps over the decoded word `decoded` at `address`, and returns the
    /// constants it writes into a GPR.
    fn step_decoded(&mut self, address: u64, decoded: PpuInstruction) -> Option<Value> {
        if let Some((gpr, value)) = self.written(decoded) {
            let lost = self.copied_lost(decoded, address);
            let unheld = self.written_unheld(decoded);
            self.marks.lost_gprs.set(gpr, lost);
            self.marks.unheld =
                (self.marks.unheld & !gpr_bit(gpr)) | if unheld { gpr_bit(gpr) } else { 0 };
            self.gprs[usize::from(gpr)].clone_from(&value);
            return value;
        }
        match decoded {
            PpuInstruction::Mtlr { rs } => {
                self.lr = self.written_by(rs, address);
                self.marks.lr_lost = self.lost(rs).cloned();
                self.marks.lr_unknown = self.marks.lr_copies & gpr_bit(rs) != 0;
                self.marks.lr_unheld = self.is_unheld(rs);
            }
            PpuInstruction::B { link, .. } => self.after_branch(address, 0b10100, link),
            PpuInstruction::Bc { bo, link, .. }
            | PpuInstruction::Bclr { bo, link, .. }
            | PpuInstruction::Bcctr { bo, link, .. } => self.after_branch(address, bo, link),
            _ if never_falls_through(&decoded) => *self = Self::default(),
            PpuInstruction::Sc { lev } => self.step_sc(lev, address, &decoded),
            PpuInstruction::PpePrivileged { raw } => self.step_privileged(raw, &decoded),
            _ => self.step_unfollowed(&decoded),
        }
        None
    }

    /// Steps over the `sc` word `decoded` at `address` with level `lev`.
    fn step_sc(&mut self, lev: u8, address: u64, decoded: &PpuInstruction) {
        self.forget_srrs();
        self.forget_written(decoded);
        // An `sc` with LEV = 1 calls the hypervisor.
        if lev == 1 {
            self.after_hypercall(address);
        }
    }

    /// Steps over `decoded`, a word that the scan follows no constant
    /// through, and marks the GPR that it writes as lost when the value can
    /// come from a lost GPR.
    ///
    /// The word gives these origins:
    /// - a move out of a register of [`spr_move`] gives the marks of the
    ///   cells that it reads;
    /// - each word of [`computed_from`] gives the origins of its lost
    ///   sources, stepped, as [`Self::computed_lost`] gives them.
    ///
    /// [`Self::step`] puts the marks of a move into such a register into
    /// [`Marks::cells`]. A GPR that the word does not surely write keeps
    /// its own mark too.
    fn step_unfollowed(&mut self, decoded: &PpuInstruction) {
        let lost = match spr_move(decoded) {
            Some(SprMove::Into(_)) => None,
            Some(SprMove::OutOf(rt)) => self
                .marks
                .cells
                .read(read_cells(decoded))
                .map(|origins| (rt, origins)),
            None => self.computed_lost(decoded),
        };
        self.forget_written(decoded);
        if let Some((rt, origins)) = lost {
            self.marks.lost_gprs.join_gpr(rt, &origins);
        }
    }

    /// The origins of each lost GPR of `sources`, a mask with bit `n` set
    /// for GPR `n`, stepped. The result is `None` when no such GPR is lost.
    ///
    /// A copy of an LR that the scan does not know gives a mark that names
    /// no drop: a value that a word moves or computes from the copy need
    /// not be the return point.
    fn sources_lost(&self, sources: u32) -> Option<Origins> {
        let mut origins = None;
        for gpr in gprs_of(sources) {
            join_origins(&mut origins, self.lost(gpr));
            if (self.marks.lr_copies | self.marks.lr_stepped) & gpr_bit(gpr) != 0 {
                join_origins(&mut origins, Some(&Origins::unnamed()));
            }
        }
        origins.map(|origins| origins.stepped())
    }

    /// The GPR that the word `decoded` of [`computed_from`] writes and its
    /// origins, when a source of the word is lost.
    ///
    /// A word that adds XER\[CA\] into its result also takes the mark of
    /// that cell as a source.
    ///
    /// The origins are those of each lost source, stepped. So a mark that
    /// keeps one progression loses it, and a mark of TOCs alone becomes a
    /// mark of any value.
    fn computed_lost(&self, decoded: &PpuInstruction) -> Option<(u8, Origins)> {
        let (rt, sources) = computed_from(decoded)?;
        let mut origins = None;
        for gpr in gprs_of(sources) {
            join_origins(&mut origins, self.lost(gpr));
        }
        join_origins(
            &mut origins,
            self.marks.cells.read(computed_cells(decoded)).as_ref(),
        );
        origins.map(|origins| (rt, origins.stepped()))
    }

    /// Steps over the privileged word `raw`, and copies a lost mark into or out of SRR0, SRR1, HSRR0 or HSRR1.
    fn step_privileged(&mut self, raw: u32, decoded: &PpuInstruction) {
        match MsrWord::of(raw) {
            Some(MsrWord::MtSrr0 { rs }) => {
                self.srr0 = self.gpr(rs).cloned();
                self.marks.srr0_lost = self.lost(rs).cloned();
            }
            Some(MsrWord::MtSrr1 { rs }) => {
                self.srr1 = self.gpr(rs).cloned();
                self.marks.srr1_lost = self.lost(rs).cloned();
            }
            _ => {
                self.note_hsrr_write(raw);
                let lost = self.lost_srr_copy(raw);
                self.step_unfollowed(decoded);
                if let Some((rt, origins)) = lost {
                    let mut joined = self.lost(rt).cloned();
                    join_origins(&mut joined, Some(&origins));
                    self.marks.lost_gprs.set(rt, joined);
                }
            }
        }
    }

    /// The lost marks of SRR0, SRR1, HSRR0 and HSRR1, in that order.
    ///
    /// A branch alters only CTR and LR, so `JoinFlow` carries these marks
    /// across calls, indirect branches and returns.
    ///
    /// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
    pub(super) fn srr_marks(&self) -> [Option<&Origins>; 4] {
        [
            self.marks.srr0_lost.as_ref(),
            self.marks.srr1_lost.as_ref(),
            self.marks.hsrr0_lost.as_ref(),
            self.marks.hsrr1_lost.as_ref(),
        ]
    }

    /// The marks that [`Self::srr_marks`] gives, to write.
    pub(super) fn srr_marks_mut(&mut self) -> [&mut Option<Origins>; 4] {
        [
            &mut self.marks.srr0_lost,
            &mut self.marks.srr1_lost,
            &mut self.marks.hsrr0_lost,
            &mut self.marks.hsrr1_lost,
        ]
    }

    /// Sets the lost mark of HSRR0 or HSRR1 from RS when the word `raw`
    /// is an `mtspr` into that register.
    ///
    /// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, and it copies RS into the SPR that its SPR field names.
    fn note_hsrr_write(&mut self, raw: u32) {
        if (raw >> 26, (raw >> 1) & 0x3FF) != (31, 467) {
            return;
        }
        let rs = ((raw >> 21) & 0x1F) as u8;
        let lost = self.lost(rs).cloned();
        match spr_number(raw) {
            SPR_HSRR0 => self.marks.hsrr0_lost = lost,
            SPR_HSRR1 => self.marks.hsrr1_lost = lost,
            _ => {}
        }
    }

    /// Adds to r2 the TOCs that `toc` gives a word.
    ///
    /// `every` holds each TOC that a descriptor gives.
    ///
    /// A TOC can enter r2, so r2 keeps no known MSR bit there. When no
    /// path brings a value that a word wrote into r2, r2 holds a TOC or a
    /// constant of the paths. So r2 then holds no value for which the scan
    /// keeps no constant and no lost mark. The lost mark of each register
    /// that can hold such a value then keeps no single step, as
    /// [`Self::forget_unheld_steps`] gives it.
    pub(super) fn enter_toc(&mut self, toc: WordToc, every: &Value) {
        self.gprs[2] = toc.in_r2(self.gprs[2].take(), every);
        if toc.toc != FunctionToc::Outside {
            self.msr.forget_gpr(2);
            if !toc.written {
                self.marks.unheld &= !gpr_bit(2);
            }
        }
        self.forget_unheld_steps();
    }

    /// Forgets the constants and the lost marks of SRR0 and SRR1.
    ///
    /// [PPC-Book3 p:73 s:5.5.13] A System Call interrupt sets SRR0 and SRR1.
    fn forget_srrs(&mut self) {
        self.srr0 = None;
        self.srr1 = None;
        self.marks.srr0_lost = None;
        self.marks.srr1_lost = None;
    }

    /// Adds to LR the values that lv1's return from the hypercall at
    /// `address` can leave there.
    ///
    /// The return through `hrfid` writes [`HRFID_EARLY_LR`] or
    /// [`HRFID_LR`], by the firmware. The return past the table keeps the
    /// LR of the caller. The scan does not know the firmware or which
    /// return a number takes. So LR keeps its constants and marks, and it
    /// gains both values, keyed by the `sc`. An LR with no constant before
    /// the `sc` can then also hold a value that the scan does not know, as
    /// a join gives it.
    ///
    /// [OFW-4.93 lv1 a:0x1050] The return's last `bnel` writes LR = 0x1054.
    /// [OFW-1.94 lv1 a:0x0A98] The return's last `bnel` writes LR = 0x0A9C.
    /// [PPC-Book1 p:26 s:2.4.2] The registers that `sc` alters depend on the system service.
    fn after_hypercall(&mut self, address: u64) {
        self.marks.lr_unknown |= self.lr.is_empty();
        let returned = Value::sorted(vec![HRFID_EARLY_LR, HRFID_LR]);
        self.lr
            .entry(address)
            .and_modify(|own| *own = own.clone().union(&returned))
            .or_insert(returned);
    }

    /// The GPR that the word `raw` copies SRR0, SRR1, HSRR0 or HSRR1 into
    /// and the origins of that register, when that register is lost.
    ///
    /// [PPC-Book3 p:21 s:3.4] `mfspr` is primary opcode 31 with extended opcode 339, and it places the SPR that its SPR field names into RT.
    fn lost_srr_copy(&self, raw: u32) -> Option<(u8, Origins)> {
        if (raw >> 26, (raw >> 1) & 0x3FF) != (31, 339) {
            return None;
        }
        let lost = match spr_number(raw) {
            SPR_SRR0 => self.marks.srr0_lost.as_ref(),
            SPR_SRR1 => self.marks.srr1_lost.as_ref(),
            SPR_HSRR0 => self.marks.hsrr0_lost.as_ref(),
            SPR_HSRR1 => self.marks.hsrr1_lost.as_ref(),
            _ => None,
        };
        lost.map(|origins| (((raw >> 21) & 0x1F) as u8, origins.clone()))
    }

    /// Where the word `raw` at `address` can put control into real mode.
    ///
    /// An `mtmsr` or `mtmsrd` with L = 1 sets only MSR\[EE\] and
    /// MSR\[RI\], so it gives no address. The scan does not follow HSRR0
    /// and HSRR1, so an `hrfid` can put control into real mode at an
    /// address that the scan does not know.
    ///
    /// The address depends on the MSR value only through MSR\[SF\] and
    /// MSR bit 1, so the step uses one MSR value of each kind. An MSR
    /// value that the scan does not know can clear IR and PR with SF at 0
    /// or at 1. These values cannot put control into real mode:
    /// - a value whose known bits set MSR\[IR\] or MSR\[PR\] to 1;
    /// - for an `mtmsr` or `mtmsrd`, a value that holds MSR\[IR\] and
    ///   MSR\[PR\] of the word, which leaves the mode as it was.
    ///
    /// The census takes an `rfid` whose SRR0 and SRR1 hold the interrupted
    /// context to resume an interrupted word in the mode of that word, as
    /// [`SrrRestore`] states. So such an `rfid` gives no address.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
    /// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
    /// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and leaves MSR bits 0:31 unchanged.
    pub(super) fn real_mode_switch(&self, address: u64, raw: u32) -> Switch {
        let Some((msr, next, sets_sf, bits)) = self.msr_write(address, raw) else {
            return Switch::None;
        };
        if MsrWord::of(raw) == Some(MsrWord::Rfid) && self.srr_restore.restores_context() {
            return Switch::None;
        }
        if msr.is_none() && !sets_srr_target(raw) && bits.keeps_ir() {
            return Switch::None;
        }
        let kinds = fetch_kinds(msr, bits, false);
        if kinds.is_empty() {
            return Switch::None;
        }
        let Some(next) = next else {
            return Switch::Unbounded;
        };
        Switch::To(
            kinds
                .iter()
                .flat_map(|&msr| {
                    next.constants().iter().map(move |&next| {
                        if sets_sf {
                            fetch_address(next, msr)
                        } else {
                            next
                        }
                    })
                })
                .collect(),
        )
    }

    /// Whether the word `raw` is an `mtmsr` or an `mtmsrd` with L = 0 that
    /// sets MSR\[IR\] to 1 on each path to it.
    ///
    /// The word sets MSR\[IR\] to 1 in one of these cases:
    /// - the known bits of its value set MSR\[IR\] or MSR\[PR\] to 1;
    /// - each constant of the GPR has MSR\[IR\] or MSR\[PR\] at 1.
    ///
    /// The switch scan that asks this enters each join with no constant,
    /// and the word after a call is a join. So a GPR with a constant holds
    /// no other value there, as for [`Self::real_mode_switch`].
    ///
    /// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
    /// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and leaves MSR bits 0:31 unchanged.
    pub(super) fn sets_translation(&self, raw: u32) -> bool {
        let Some(MsrWord::Mtmsrd { rs } | MsrWord::Mtmsr { rs }) = MsrWord::of(raw) else {
            return false;
        };
        self.msr.gpr(rs).sets_ir()
            || self.gpr(rs).is_some_and(|value| {
                let constants = value.constants();
                !constants.is_empty() && constants.iter().all(|&msr| msr & (MSR_IR | MSR_PR) != 0)
            })
    }

    /// The words that the word `raw` can enter with MSR\[IR\] at 1, when it
    /// is an `rfid` and the scan knows SRR0.
    ///
    /// The fetch address depends on MSR\[SF\] of the new MSR, which `rfid`
    /// sets from SRR1 bits 0 and 1. So the set holds the address of each
    /// SRR0 constant under each MSR\[SF\] that SRR1 can give. An SRR1 that
    /// the scan does not know can set IR with SF at 0 or at 1. An SRR1
    /// that can hold a constant that the scan dropped can do so too.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` places the OR of SRR1 bits 0 and 1 into MSR\[SF\].
    /// [PPC-Book3 p:13 s:2.3] `rfid` fetches from SRR0 0:61 || 0b00 when SF = 1 in the new MSR, and from 32 zeros || SRR0 32:61 || 0b00 when SF = 0.
    pub(super) fn translated_rfid_targets(&self, raw: u32) -> BTreeSet<u64> {
        let (Some(MsrWord::Rfid), Some(srr0)) = (MsrWord::of(raw), &self.srr0) else {
            return BTreeSet::new();
        };
        fetch_kinds(self.known_srr1(), self.msr.srr1(), true)
            .into_iter()
            .flat_map(|msr| {
                srr0.constants()
                    .iter()
                    .map(move |&srr0| fetch_address(srr0 & !0b11, msr))
            })
            .collect()
    }

    /// The origins of SRR0 when the word `raw` is an `rfid` that can
    /// leave MSR\[IR\] at 1 with a lost SRR0.
    ///
    /// A lost SRR0 can hold a constant that the scan dropped. The image
    /// need not name that constant, so the `rfid` can enter a word that
    /// the bound does not hold, with MSR\[SF\] at 0 or at 1.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
    pub(super) fn translated_rfid_lost(&self, raw: u32) -> Option<&Origins> {
        if MsrWord::of(raw) != Some(MsrWord::Rfid)
            || fetch_kinds(self.known_srr1(), self.msr.srr1(), true).is_empty()
        {
            return None;
        }
        self.marks.srr0_lost.as_ref()
    }

    /// The origins of SRR0 when the word `raw` is an `rfid` that can
    /// clear MSR\[IR\] with a lost SRR0.
    ///
    /// A lost SRR0 can hold a constant that the scan dropped, and the
    /// image need not name the real address of that constant. So the
    /// `rfid` can enter a word that the bound does not hold, as for
    /// [`Self::translated_rfid_lost`].
    ///
    /// A lost mark shows that a path wrote SRR0, so the context restore
    /// premise of [`Self::real_mode_switch`] does not apply.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
    /// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
    pub(super) fn real_rfid_lost(&self, raw: u32) -> Option<&Origins> {
        if MsrWord::of(raw) != Some(MsrWord::Rfid)
            || fetch_kinds(self.known_srr1(), self.msr.srr1(), false).is_empty()
        {
            return None;
        }
        self.marks.srr0_lost.as_ref()
    }

    /// The origins of the lost marks of the SPR cell and of HSRR0 when
    /// the word `raw` is an `hrfid` and one of them holds a mark.
    ///
    /// The scan does not follow the HSRR0 constants. So when a path put a
    /// lost GPR into HSRR0, HSRR0 can hold a constant that the scan
    /// dropped, and the `hrfid` can enter a word that the bound does not
    /// hold. A move into HSRR0 also writes the SPR cell. The HSRR0 mark
    /// passes calls and indirect branches, and the SPR cell does not. The
    /// scan does not follow HSRR1 either, so the new MSR can leave
    /// MSR\[IR\] at 1.
    ///
    /// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
    pub(super) fn translated_hrfid_lost(&self, raw: u32) -> Option<Origins> {
        if MsrWord::of(raw) != Some(MsrWord::Hrfid) {
            return None;
        }
        let mut origins = self.marks.cells.read(Cells::SPR);
        join_origins(&mut origins, self.marks.hsrr0_lost.as_ref());
        origins
    }

    /// The SRR1 constants, or `None` when SRR1 can also hold a constant
    /// that the scan dropped.
    fn known_srr1(&self) -> Option<&Value> {
        self.srr1
            .as_ref()
            .filter(|_| self.marks.srr1_lost.is_none())
    }

    /// Where the word `raw` at `address` can put control into 32-bit
    /// mode with MSR\[IR\] at `ir`.
    ///
    /// In 32-bit mode, MSR\[SF\] and MSR bit 1 are 0. An `mtmsr` leaves
    /// both bits as they are, so it gives no address.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` places the OR of SRR1 bits 0 and 1 into MSR\[SF\].
    /// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
    /// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and leaves MSR bits 0:31 unchanged.
    pub(super) fn mode32_switch(&self, address: u64, raw: u32, ir: bool) -> Switch {
        let Some((msr, next, true, bits)) = self.msr_write(address, raw) else {
            return Switch::None;
        };
        if msr.is_none() && !sets_srr_target(raw) && bits.keeps_sf() {
            return Switch::None;
        }
        if !fetch_kinds(msr, bits, ir).contains(&0) {
            return Switch::None;
        }
        let Some(next) = next else {
            return Switch::Unbounded;
        };
        Switch::To(
            next.constants()
                .iter()
                .map(|&next| fetch_address(next, 0))
                .collect(),
        )
    }

    /// What the word `raw` at `address` does to MSR and to the next fetch.
    ///
    /// The result is `None` for a word that does not set MSR\[IR\]. Else
    /// it holds:
    /// - the MSR constants that the word sets MSR\[IR\] from;
    /// - the address of the next fetch;
    /// - whether the word also sets MSR\[SF\];
    /// - the bits of the MSR value that the scan knows, as
    ///   [`MsrValues`] gives them.
    ///
    /// The MSR constants or the address are `None` when the scan does
    /// not know them.
    fn msr_write(&self, address: u64, raw: u32) -> Option<MsrWrite<'_>> {
        let next = || address.checked_add(4).map(Value::One);
        Some(match MsrWord::of(raw)? {
            MsrWord::Rfid => (
                self.known_srr1(),
                self.srr0.as_ref().map(|srr0| srr0.map(|srr0| srr0 & !0b11)),
                true,
                self.msr.srr1(),
            ),
            MsrWord::Hrfid => (None, None, true, MsrBits::default()),
            MsrWord::Mtmsrd { rs } => (self.gpr(rs), next(), true, self.msr.gpr(rs)),
            MsrWord::Mtmsr { rs } => (self.gpr(rs), next(), false, self.msr.gpr(rs)),
            MsrWord::MtSrr0 { .. } | MsrWord::MtSrr1 { .. } => return None,
        })
    }

    /// Forgets the constant in each GPR that `decoded` writes.
    ///
    /// A GPR that the word does not surely write can keep a constant that
    /// the scan dropped, so it keeps its mark.
    fn forget_written(&mut self, decoded: &PpuInstruction) {
        let mut bits = written_gprs(decoded);
        self.marks.unheld |= bits;
        while bits != 0 {
            self.gprs[bits.trailing_zeros() as usize] = None;
            bits &= bits - 1;
        }
        self.marks.lost_gprs.forget(surely_written_gprs(decoded));
    }

    /// Whether `gpr` can also hold a constant that the scan dropped.
    #[cfg(test)]
    pub(super) fn is_lost(&self, gpr: u8) -> bool {
        self.lost(gpr).is_some()
    }

    /// The origins of `gpr` when it can also hold a constant that the
    /// scan dropped.
    pub(super) fn lost(&self, gpr: u8) -> Option<&Origins> {
        self.marks.lost_gprs.get(gpr)
    }

    /// The origins of the GPR that `decoded` at `address` builds, when its
    /// source can hold a constant that the scan dropped.
    ///
    /// These steps give these origins:
    /// - a word that copies its source unchanged gives the origins of the
    ///   source;
    /// - an add of a constant gives them as [`Origins::added`] states;
    /// - any other step gives them stepped.
    fn copied_lost(&self, decoded: PpuInstruction, address: u64) -> Option<Origins> {
        if let PpuInstruction::Mflr { .. } = decoded {
            return self.marks.lr_lost.clone();
        }
        let step = GprStep::of(decoded)?;
        let origins = self.lost(step.source?)?;
        Some(match step.step {
            step if step.keeps_value() => origins.clone(),
            Step::Add(add) => origins.added(add, address),
            Step::Or(_) | Step::RotateAnd { .. } => origins.stepped(),
        })
    }

    /// Whether the GPR that `decoded` builds can hold a value for which
    /// the scan keeps no constant and no lost mark, as [`Marks::unheld`]
    /// holds it.
    fn written_unheld(&self, decoded: PpuInstruction) -> bool {
        if let PpuInstruction::Mflr { .. } = decoded {
            return self.lr_is_unheld();
        }
        GprStep::of(decoded)
            .and_then(|step| step.source)
            .is_some_and(|source| self.is_unheld(source))
    }

    /// Whether `gpr` can hold a value for which the scan keeps no
    /// constant and no lost mark.
    fn is_unheld(&self, gpr: u8) -> bool {
        self.marks.unheld & gpr_bit(gpr) != 0
            || (self.gpr(gpr).is_none() && self.lost(gpr).is_none())
    }

    /// Whether LR can hold a value for which the scan keeps no constant
    /// and no lost mark.
    pub(super) fn lr_is_unheld(&self) -> bool {
        self.marks.lr_unheld
            || self.marks.lr_unknown
            || (self.lr.is_empty() && self.marks.lr_lost.is_none())
    }

    /// The GPRs that can hold a value for which the scan keeps no
    /// constant and no lost mark, as a mask with bit `n` set for GPR `n`.
    pub(super) fn unheld_gprs(&self) -> u32 {
        (0..32u8)
            .filter(|&gpr| self.is_unheld(gpr))
            .fold(0, |mask, gpr| mask | gpr_bit(gpr))
    }

    /// Forgets each constant, mark and known MSR bit at a join that the
    /// path reaches by a fall-through.
    ///
    /// The SRR bits that hold the interrupted context stay as
    /// [`SrrRestore::at_join`] gives them.
    pub(super) fn enter_join(&mut self) {
        let srr_restore = self.srr_restore.at_join();
        *self = Self::default();
        self.srr_restore = srr_restore;
    }

    /// Takes each GPR and LR to hold also a value for which the scan
    /// keeps no constant and no lost mark, as at a word that an indirect
    /// branch can enter from a path that the scan does not follow.
    pub(super) fn enter_unheld(&mut self) {
        self.marks.unheld = u32::MAX;
        self.marks.lr_unheld = true;
        self.marks.stack.called();
        self.msr = MsrValues::default();
        self.srr_restore = SrrRestore::forgotten();
    }

    /// The GPR that `decoded` writes and the constant it writes there,
    /// for a word that builds a constant.
    ///
    /// [PPC-Book1 p:82 s:3.3.13] `mflr`, a form of `mfspr`, copies LR into RT.
    fn written(&self, decoded: PpuInstruction) -> Option<(u8, Option<Value>)> {
        if let PpuInstruction::Mflr { rt } = decoded {
            let lr = self.lr.values().cloned().reduce(|one, two| one.union(&two));
            return Some((rt, lr));
        }
        let GprStep { rt, source, step } = GprStep::of(decoded)?;
        let value = match source {
            Some(gpr) => self
                .gpr(gpr)
                .map(|value| value.map(|value| step.apply(value))),
            None => Some(Value::One(step.apply(0))),
        };
        Some((rt, value))
    }

    pub(super) fn gpr(&self, gpr: u8) -> Option<&Value> {
        self.gprs.get(usize::from(gpr))?.as_ref()
    }

    /// The constants in `gpr`, which the word at `address` copies into LR.
    ///
    /// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr`, forms of `mtspr`, copy RS into LR or CTR.
    fn written_by(&self, gpr: u8, address: u64) -> BTreeMap<u64, Value> {
        self.gpr(gpr)
            .map(|value| BTreeMap::from([(address, value.clone())]))
            .unwrap_or_default()
    }

    /// The GPR that `decoded` writes from LR or from a copy of an LR that
    /// the scan does not know, and how it writes it.
    ///
    /// A word that computes its result from a stepped copy steps it, even
    /// when the word gives its source unchanged.
    ///
    /// An `mflr` copies an LR that the scan does not know when one of these
    /// is true:
    /// - [`Self::lr`] holds no constant;
    /// - LR can also hold a value that the scan does not know.
    ///
    /// A load from the stack also writes a GPR from the slots
    /// of [`Marks::lr_copy_slots`] and [`Marks::lr_stepped_slots`], as
    /// [`Self::loaded_lr_copies`] gives.
    ///
    /// [PPC-Book1 p:82 s:3.3.13] `mflr`, a form of `mfspr`, copies LR into RT.
    fn lr_copy_write(&self, decoded: &PpuInstruction) -> LrCopyWrites {
        if let PpuInstruction::Mflr { rt } = *decoded {
            let copied = self.lr.is_empty() || self.marks.lr_unknown;
            return LrCopyWrites {
                copies: if copied { gpr_bit(rt) } else { 0 },
                stepped: 0,
            };
        }
        let mut writes = self.loaded_lr_copies(decoded);
        let tracked = self.marks.lr_copies | self.marks.lr_stepped;
        if tracked == 0 {
            return writes;
        }
        let Some((rt, sources)) = computed_from(decoded) else {
            return writes;
        };
        if sources & tracked == 0 {
            return writes;
        }
        let unchanged = sources & self.marks.lr_stepped == 0
            && (matches!(decoded, PpuInstruction::Mr { .. })
                || GprStep::of(*decoded).is_some_and(|step| step.step.keeps_value()));
        if unchanged {
            writes.copies |= gpr_bit(rt);
        } else {
            writes.stepped |= gpr_bit(rt);
        }
        writes
    }

    /// The GPRs that the load `decoded` fills from the slots of
    /// [`Marks::lr_copy_slots`] and [`Marks::lr_stepped_slots`].
    ///
    /// [`StackRefs::placed`] places the load, through r1 or through a GPR
    /// that holds r1 plus a constant. A GPR gets a copy when it loads all
    /// eight bytes of one slot of [`Marks::lr_copy_slots`] in their order,
    /// and no other slot of either set holds one of those bytes. A GPR gets
    /// a stepped copy when it loads any other byte of a slot of either set,
    /// because a part of the return point or a stepped return point is not
    /// the return point.
    ///
    /// A load from an offset that the flow cannot place, such as an indexed
    /// load through r1, gets no copy. This is a known gap: with a stepped
    /// copy there, the census of the 4.93 kernel ran past a 300 s cap.
    ///
    /// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
    /// [PPC-Book1 p:44 s:3.3.4] `lhbrx` and `lwbrx` load the bytes of the halfword or the word at EA in reverse order.
    /// [CBE-Handbook p:733 s:A.2] The PPE adds `ldbrx`, which loads the doubleword at EA into RT with its bytes in reverse order.
    fn loaded_lr_copies(&self, decoded: &PpuInstruction) -> LrCopyWrites {
        let mut writes = LrCopyWrites::default();
        if self.marks.lr_copy_slots.is_empty() && self.marks.lr_stepped_slots.is_empty() {
            return writes;
        }
        let Some(placed) = self
            .marks
            .stack
            .placed(decoded)
            .filter(|placed| placed.access.load != Load::None)
        else {
            return writes;
        };
        for part in &placed.access.parts {
            let Some(gpr) = part.gpr else {
                continue;
            };
            let Place::At { by, .. } = placed.place else {
                continue;
            };
            let (offset, width) = (part.slot.0 + by, part.slot.1);
            let end = offset + i64::from(width);
            let overlaps =
                |&&(held, held_width): &&Slot| held < end && offset < held + i64::from(held_width);
            if self
                .marks
                .lr_stepped_slots
                .iter()
                .any(|slot| overlaps(&slot))
            {
                writes.stepped |= gpr_bit(gpr);
                continue;
            }
            let mut held = self.marks.lr_copy_slots.iter().filter(overlaps);
            match (held.next(), held.next()) {
                (None, _) => {}
                (Some(&slot), None)
                    if slot == (offset, width)
                        && width == 8
                        && part.shift == 0
                        && !placed.reversed =>
                {
                    writes.copies |= gpr_bit(gpr);
                }
                _ => writes.stepped |= gpr_bit(gpr),
            }
        }
        writes
    }

    /// Updates [`Marks::lr_copy_slots`] and [`Marks::lr_stepped_slots`] for
    /// a store into the stack or a write of r1 that `decoded` makes, and
    /// steps [`Marks::stack`].
    ///
    /// The update reads the copies in the GPRs before the step.
    /// [`StackRefs::placed`] places a store, through r1 or through a GPR
    /// that holds r1 plus a constant. A store at an offset that the flow
    /// cannot place changes neither set. A sure write of r1 that
    /// [`StackRefs::step`] places moves each slot, and drops each slot that
    /// the move takes out of [`SLOT_REACH`]. Each other sure write of r1
    /// clears both sets. A word that can leave r1 unchanged, such as `sc`,
    /// keeps both sets, as [`StackRefs::step`] keeps r1.
    ///
    /// [PPC-Book1 p:40 s:3.3.3] A store with update places EA into RA.
    fn step_lr_copy_slots(&mut self, decoded: &PpuInstruction) {
        let marks = &self.marks;
        let tracked = !marks.lr_copy_slots.is_empty()
            || !marks.lr_stepped_slots.is_empty()
            || marks.lr_copies | marks.lr_stepped != 0;
        if let Some(placed) = marks
            .stack
            .placed(decoded)
            .filter(|placed| tracked && placed.access.load == Load::None)
        {
            if let Place::At { by, surely } = placed.place {
                for part in &placed.access.parts {
                    let slot = (part.slot.0 + by, part.slot.1);
                    self.store_lr_copy_slot(part.gpr, slot, surely, placed.reversed);
                }
            }
        }
        let by = self.marks.stack.step(decoded);
        if !tracked || surely_written_gprs(decoded) & gpr_bit(1) == 0 {
            return;
        }
        for slots in [
            &mut self.marks.lr_copy_slots,
            &mut self.marks.lr_stepped_slots,
        ] {
            let Some(by) = by else {
                slots.clear();
                continue;
            };
            *slots = slots
                .iter()
                .filter_map(|&(offset, width)| {
                    let offset = offset.checked_sub(by)?;
                    SLOT_REACH.contains(&offset).then_some((offset, width))
                })
                .collect();
        }
    }

    /// Updates [`Marks::lr_copy_slots`] and [`Marks::lr_stepped_slots`] for
    /// the store of `gpr` into `slot`, or of an FPR when `gpr` is `None`.
    ///
    /// A store that `surely` reaches the slot removes each slot of both
    /// sets that it writes a byte of. A slot that it writes in part leaves
    /// the bytes that it does not write as slots of their own. These
    /// stores add their own slot:
    /// - a store of a GPR of [`Marks::lr_copies`] adds it to
    ///   [`Marks::lr_copy_slots`], or to [`Marks::lr_stepped_slots`] when it
    ///   is `reversed`;
    /// - a store of a GPR of [`Marks::lr_stepped`] adds it to
    ///   [`Marks::lr_stepped_slots`].
    ///
    /// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
    /// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
    /// [PPC-Book1 p:45 s:3.3.4] `sthbrx` and `stwbrx` store the bytes of RS in reverse order.
    /// [CBE-Handbook p:734 s:A.2] The PPE adds `sdbrx`, which stores the doubleword of RS at EA with its bytes in reverse order.
    fn store_lr_copy_slot(&mut self, gpr: Option<u8>, slot: Slot, surely: bool, reversed: bool) {
        let bit = gpr.map_or(0, gpr_bit);
        let marks = &mut self.marks;
        let (copies, stepped) = if reversed {
            (0, marks.lr_copies | marks.lr_stepped)
        } else {
            (marks.lr_copies, marks.lr_stepped)
        };
        let sets = [
            (&mut marks.lr_copy_slots, copies),
            (&mut marks.lr_stepped_slots, stepped),
        ];
        for (slots, held_by) in sets {
            if surely {
                overwrite_slot(slots, slot);
            }
            if held_by & bit != 0 {
                slots.insert(slot);
            }
        }
    }

    /// Updates the copies of an LR that the scan does not know after the
    /// step over `decoded`, and marks a stepped copy as lost.
    ///
    /// `writes` is what [`Self::lr_copy_write`] gave before the step. A GPR
    /// that the word surely writes holds no copy and no stepped copy, unless
    /// `writes` puts one there.
    fn after_lr_copy_write(&mut self, decoded: &PpuInstruction, writes: LrCopyWrites) {
        if self.marks.lr_copies | self.marks.lr_stepped != 0 {
            let written = surely_written_gprs(decoded);
            self.marks.lr_copies &= !written;
            self.marks.lr_stepped &= !written;
        }
        self.marks.lr_copies |= writes.copies;
        self.marks.lr_stepped |= writes.stepped;
        for rt in gprs_of(writes.stepped) {
            self.marks.lost_gprs.join_gpr(rt, &Origins::unnamed());
        }
    }

    /// Steps over a branch at `address` with the BO field `bo`, which
    /// writes LR when `link` is set.
    ///
    /// The routine that a branch with `link` calls can write SRR0 and
    /// SRR1, so the step forgets their constants. The routine can also
    /// leave these registers unchanged, so SRR0, SRR1, HSRR0, HSRR1 and
    /// [`Marks::cells`] keep their lost marks.
    ///
    /// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
    /// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
    fn after_branch(&mut self, address: u64, bo: u8, link: bool) {
        if !falls_through(bo, link) {
            *self = Self::default();
            return;
        }
        if link {
            // The scan does not join what the routine of the call leaves
            // in the GPRs back into the word after it. The routine can
            // write each GPR.
            self.marks.unheld = u32::MAX;
            self.marks.stack.called();
            self.srr0 = None;
            self.srr1 = None;
            self.marks.lr_lost = None;
            self.marks.lr_unknown = false;
            self.marks.lr_unheld = false;
            self.lr = address
                .checked_add(4)
                .map(|value| BTreeMap::from([(address, Value::One(value))]))
                .unwrap_or_default();
        }
    }
}

/// What a word that writes MSR does, as [`Constants::msr_write`] gives
/// it: the MSR constants, the next fetch address, whether the word sets
/// MSR\[SF\], and the known bits of the MSR value.
type MsrWrite<'c> = (Option<&'c Value>, Option<Value>, bool, MsrBits);

/// Whether the word `raw` is an `rfid` or an `hrfid`, whose next fetch
/// address is SRR0 or HSRR0 and not the next word.
///
/// An `rfid` with an SRR1 that holds the MSR of the word keeps the mode,
/// but puts control at SRR0. So the scan takes it to switch as for an
/// SRR1 that it does not know.
pub(super) fn sets_srr_target(raw: u32) -> bool {
    matches!(MsrWord::of(raw), Some(MsrWord::Rfid | MsrWord::Hrfid))
}

/// The MSR\[SF\] and MSR bit 1 of each MSR constant of `msr` that sets
/// MSR\[IR\] to `ir`.
///
/// An MSR value that the scan does not know can set IR to 0 or to 1, with
/// SF at 0 or at 1. The bits of `bits` narrow that:
/// - a value with MSR\[IR\] or MSR\[PR\] at 1 sets IR to 1;
/// - a value with MSR\[SF\] or MSR bit 1 at 1 sets SF to 1.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
/// [PPC-Book3 p:13 s:2.3] `rfid` places the OR of SRR1 bits 0 and 1 into MSR\[SF\].
fn fetch_kinds(msr: Option<&Value>, bits: MsrBits, ir: bool) -> BTreeSet<u64> {
    match msr {
        Some(msr) => msr
            .constants()
            .iter()
            .filter(|&&msr| (msr & (MSR_IR | MSR_PR) != 0) == ir)
            .map(|&msr| msr & (MSR_SF | MSR_BIT1))
            .collect(),
        None if bits.sets_ir() && !ir => BTreeSet::new(),
        None if bits.sets_sf() => BTreeSet::from([MSR_SF]),
        None => BTreeSet::from([0, MSR_SF]),
    }
}

/// Whether the word `raw` ends each path through it.
///
/// These words end a path, as in [`Constants::step`]:
/// - a word that does not decode;
/// - a word that never falls through.
pub(super) fn ends_path(raw: u32) -> bool {
    match crate::decode::decode(raw) {
        Err(_) => true,
        Ok(PpuInstruction::B { link, .. }) => !falls_through(0b10100, link),
        Ok(
            PpuInstruction::Bc { bo, link, .. }
            | PpuInstruction::Bclr { bo, link, .. }
            | PpuInstruction::Bcctr { bo, link, .. },
        ) => !falls_through(bo, link),
        Ok(decoded) => never_falls_through(&decoded),
    }
}

/// A word that the scan follows a constant through: it writes `rt`
/// from one source GPR, or from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GprStep {
    pub(super) rt: u8,
    /// The source GPR, or `None` when the word steps 0.
    pub(super) source: Option<u8>,
    pub(super) step: Step,
}

/// What a [`GprStep`] does to the value of its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Adds the value.
    Add(i64),
    /// ORs the value in.
    Or(u64),
    /// Rotates left by `sh` bits, then ANDs with `mask`.
    RotateAnd { sh: u32, mask: u64 },
}

impl GprStep {
    /// The step of `decoded`, or `None` for a word that the scan does not
    /// follow a constant through.
    ///
    /// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
    /// [PPC-Book1 p:66 s:3.3.11] `ori` and `oris` OR RS with UI or UI || 0x0000 and place the result into RA.
    /// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
    /// [PPC-Book1 p:72 s:3.3.12.1] `rldicl` and `rldicr` rotate RS left by SH and AND it with MASK(MB, 63) or MASK(0, ME).
    pub(super) fn of(decoded: PpuInstruction) -> Option<Self> {
        let base = |ra: u8| (ra != 0).then_some(ra);
        let (rt, source, step) = match decoded {
            PpuInstruction::Addi { rt, ra, imm } => (rt, base(ra), Step::Add(i64::from(imm))),
            PpuInstruction::Addis { rt, ra, imm } => {
                (rt, base(ra), Step::Add(i64::from(imm) << 16))
            }
            PpuInstruction::Ori { ra, rs, imm } => (ra, Some(rs), Step::Or(u64::from(imm))),
            PpuInstruction::Oris { ra, rs, imm } => (ra, Some(rs), Step::Or(u64::from(imm) << 16)),
            PpuInstruction::Rldicl { ra, rs, sh, mb, .. } => (
                ra,
                Some(rs),
                Step::RotateAnd {
                    sh: u32::from(sh),
                    mask: u64::MAX >> mb,
                },
            ),
            PpuInstruction::Rldicr { ra, rs, sh, me, .. } => (
                ra,
                Some(rs),
                Step::RotateAnd {
                    sh: u32::from(sh),
                    mask: u64::MAX << (63 - me),
                },
            ),
            PpuInstruction::Or { ra, rs, rb, .. } if rs == rb => (ra, Some(rs), Step::Or(0)),
            _ => return None,
        };
        Some(Self { rt, source, step })
    }
}

impl Step {
    pub(super) fn apply(self, value: u64) -> u64 {
        match self {
            Self::Add(add) => value.wrapping_add_signed(add),
            Self::Or(or) => value | or,
            Self::RotateAnd { sh, mask } => value.rotate_left(sh) & mask,
        }
    }

    /// Whether the step gives each value unchanged.
    pub(super) fn keeps_value(self) -> bool {
        matches!(
            self,
            Self::Add(0)
                | Self::Or(0)
                | Self::RotateAnd {
                    sh: 0,
                    mask: u64::MAX
                }
        )
    }
}

/// The GPRs that a word writes from LR, from a copy of an LR that the
/// scan does not know, or from a stack slot that holds such a copy.
///
/// Each field is a mask with bit `n` set for GPR `n`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LrCopyWrites {
    /// The GPRs that get the value unchanged.
    copies: u32,
    /// The GPRs that get a different value computed from the copy.
    stepped: u32,
}

/// The mask with bit `gpr` set.
pub(super) fn gpr_bit(gpr: u8) -> u32 {
    1u32.checked_shl(u32::from(gpr)).unwrap_or(0)
}

/// Removes from `slots` each byte that a store into the slot at `offset`
/// with `width` bytes writes.
///
/// A slot that the store writes in part leaves the bytes that it does not
/// write as slots of their own.
fn overwrite_slot(slots: &mut BTreeSet<Slot>, (offset, width): Slot) {
    let end = offset + i64::from(width);
    let mut rest = Vec::new();
    slots.retain(|&(held, held_width)| {
        let held_end = held + i64::from(held_width);
        if held_end <= offset || end <= held {
            return true;
        }
        rest.extend(byte_run(held, offset));
        rest.extend(byte_run(end, held_end));
        false
    });
    slots.extend(rest);
}

/// The slot that covers the bytes from `offset` up to `end`, or `None`
/// when the range is empty or wider than a slot can be.
fn byte_run(offset: i64, end: i64) -> Option<Slot> {
    let width = u8::try_from(end.checked_sub(offset)?).ok()?;
    (width > 0).then_some((offset, width))
}

/// Each GPR whose bit is set in `mask`, in ascending order.
fn gprs_of(mask: u32) -> impl Iterator<Item = u8> {
    (0..32u8).filter(move |&gpr| mask & gpr_bit(gpr) != 0)
}

/// How a word moves a value between the GPRs and CR or an SPR that the
/// scan does not follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SprMove {
    /// The word moves the GPRs of the mask, with bit `n` set for GPR `n`,
    /// into such a register.
    Into(u32),
    /// The word moves such a register into the GPR.
    OutOf(u8),
}

/// How `decoded` moves a value between the GPRs and CR or an SPR that the
/// scan does not follow, or `None` for a word that moves no such value.
///
/// The scan follows LR, SRR0 and SRR1 on their own. The CTR flow follows
/// a copy of CTR in a GPR only into a later `mtctr`, so a move between CTR
/// and a GPR takes the mark too. These words move a GPR into one of the
/// other registers:
/// - `mtcrf` and `mtocrf`;
/// - `mtctr`, `mtxer`, `mtvrsave` and each other `mtspr`;
/// - `mtmsr` and `mtmsrd`;
/// - `slbmte`, from RS and RB.
///
/// These words move one of them into a GPR:
/// - `mfcr` and `mfocrf`;
/// - `mfctr`, `mfxer`, `mfvrsave`, `mfsprg3`, `mfctrl`, `mftb`, `mftbu`
///   and each other `mfspr`;
/// - `mfmsr`, `slbmfev` and `slbmfee`.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtctr` is `mtspr` of SPR 9, which copies RS into CTR.
/// [PPC-Book1 p:82 s:3.3.13] `mfctr` is `mfspr` of SPR 9, which places CTR into RT.
/// [PPC-Book1 p:83 s:3.3.13] `mtcrf` writes the CR fields that FXM selects from RS, and `mfcr` places CR into RT.
/// [PPC-Book1 p:124 s:5.1.1] `mtocrf` and `mfocrf` move one CR field between CR and a GPR.
/// [PPC-Book1 p:81 s:3.3.13] `mtspr` copies RS into the SPR that its SPR field names.
/// [PPC-Book1 p:82 s:3.3.13] `mfspr` places the SPR into RT.
/// [PPC-Book3 p:16 s:3.3.3] Problem-state software may read SPRG3 through a second SPR number.
pub(super) fn spr_move(decoded: &PpuInstruction) -> Option<SprMove> {
    use PpuInstruction as I;
    Some(match *decoded {
        I::Mtcrf { rs, .. }
        | I::Mtocrf { rs, .. }
        | I::Mtctr { rs }
        | I::Mtxer { rs }
        | I::Mtvrsave { rs } => SprMove::Into(gpr_bit(rs)),
        I::Mfcr { rt }
        | I::Mfocrf { rt, .. }
        | I::Mfctr { rt }
        | I::Mfxer { rt }
        | I::Mfvrsave { rt }
        | I::Mfsprg3 { rt }
        | I::Mfctrl { rt }
        | I::Mftb { rt }
        | I::Mftbu { rt } => SprMove::OutOf(rt),
        I::PpePrivileged { raw } => return privileged_spr_move(raw, true),
        _ => return None,
    })
}

/// How `decoded` moves a value between the GPRs and CR or an SPR for the
/// CTR flow, or `None` for a word that moves no such value.
///
/// The CTR flow follows these registers on their own:
///
/// - CTR and LR;
/// - SRR0 and HSRR0, but only into an `rfid` or an `hrfid`.
///
/// The moves of SRR0, SRR1, HSRR0 and HSRR1 still count here. So the scan
/// cannot prove a copy that an `mfspr` reads back from them. Each other
/// move is a move of [`spr_move`].
pub(super) fn ctr_flow_spr_move(decoded: &PpuInstruction) -> Option<SprMove> {
    match *decoded {
        PpuInstruction::Mtctr { .. } | PpuInstruction::Mfctr { .. } => None,
        PpuInstruction::PpePrivileged { raw } => privileged_spr_move(raw, false),
        _ => spr_move(decoded),
    }
}

/// How the privileged word `raw` moves a value between the GPRs and an SPR,
/// the MSR or an SLB entry, or `None` for a word that moves no such value.
///
/// When `follows_srrs` is set, a move of SRR0 or SRR1 is not a move.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
/// [PPC-Book3 p:21 s:3.4] `mfspr` is primary opcode 31 with extended opcode 339, RT in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
/// [PPC-Book3 p:91 s:8.3] `mtmsr` is primary opcode 31 with extended opcode 146, RS in bits 6:10 and L in bit 15.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` is primary opcode 31 with extended opcode 178, RS in bits 6:10 and L in bit 15.
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book3 p:51 s:4.11.3.1] `slbmte` takes the ESID from RB and the VSID and flags from RS.
/// [PPC-Book3 p:52 s:4.11] `slbmfev` and `slbmfee` place SLB entry fields into RT.
fn privileged_spr_move(raw: u32, follows_srrs: bool) -> Option<SprMove> {
    if raw >> 26 != 31 {
        return None;
    }
    let rt = ((raw >> 21) & 0x1F) as u8;
    let rb = ((raw >> 11) & 0x1F) as u8;
    let followed = follows_srrs && matches!(spr_number(raw), SPR_SRR0 | SPR_SRR1);
    Some(match (raw >> 1) & 0x3FF {
        467 if !followed => SprMove::Into(gpr_bit(rt)),
        146 | 178 => SprMove::Into(gpr_bit(rt)),
        402 => SprMove::Into(gpr_bit(rt) | gpr_bit(rb)),
        339 if !followed => SprMove::OutOf(rt),
        83 | 851 | 915 => SprMove::OutOf(rt),
        _ => return None,
    })
}

/// The GPR that the arithmetic, logical, rotate or shift word `decoded`
/// writes, and the GPRs that it computes the result from, as a mask.
///
/// The result is `None` for each other word. A load computes its address
/// from its base GPR but loads its result from storage, so it is such a
/// word. The update form of a load or a store also places that address
/// into RA. For that form the result is RA, which the word computes from
/// RA, and also from RB for an indexed form.
///
/// [PPC-Book1 p:33 s:3.3.2] A load with update places the EA into RA.
/// [PPC-Book1 p:40 s:3.3.3] A store with update places the EA into RA.
/// [PPC-Book1 p:105 s:4.6.2] A floating-point load with update places (RA) + EXTS(D), or (RA) + (RB), into RA.
/// [PPC-Book1 p:107 s:4.6.3] A floating-point store with update writes the EA into RA.
/// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:51 s:3.3.8] An arithmetic instruction places its result into RT.
/// [PPC-Book1 p:65 s:3.3.11] A logical instruction places its result into RA.
/// [PPC-Book1 p:71 s:3.3.12] A rotate or shift instruction returns its result to a GPR, RA.
/// [PPC-Book1 p:76 s:3.3.12.1] `rldimi` inserts the rotated RS into RA under the mask, so the result also holds bits of RA.
pub(super) fn computed_from(decoded: &PpuInstruction) -> Option<(u8, u32)> {
    use PpuInstruction as I;
    let base = |ra: u8| if ra == 0 { 0 } else { gpr_bit(ra) };
    Some(match *decoded {
        I::Addi { rt, ra, .. } | I::Addis { rt, ra, .. } => (rt, base(ra)),
        I::Subfic { rt, ra, .. }
        | I::Mulli { rt, ra, .. }
        | I::Addic { rt, ra, .. }
        | I::AddicDot { rt, ra, .. }
        | I::Neg { rt, ra, .. }
        | I::Addze { rt, ra, .. }
        | I::Subfze { rt, ra, .. }
        | I::Subfme { rt, ra, .. }
        | I::Addme { rt, ra, .. } => (rt, gpr_bit(ra)),
        I::Add { rt, ra, rb, .. }
        | I::Subf { rt, ra, rb, .. }
        | I::Subfc { rt, ra, rb, .. }
        | I::Addc { rt, ra, rb, .. }
        | I::Subfe { rt, ra, rb, .. }
        | I::Adde { rt, ra, rb, .. }
        | I::Mullw { rt, ra, rb, .. }
        | I::Mulhwu { rt, ra, rb, .. }
        | I::Mulhw { rt, ra, rb, .. }
        | I::Mulhdu { rt, ra, rb, .. }
        | I::Mulhd { rt, ra, rb, .. }
        | I::Mulld { rt, ra, rb, .. }
        | I::Divw { rt, ra, rb, .. }
        | I::Divwu { rt, ra, rb, .. }
        | I::Divd { rt, ra, rb, .. }
        | I::Divdu { rt, ra, rb, .. } => (rt, gpr_bit(ra) | gpr_bit(rb)),
        I::Or { ra, rs, rb, .. }
        | I::Orc { ra, rs, rb, .. }
        | I::And { ra, rs, rb, .. }
        | I::Andc { ra, rs, rb, .. }
        | I::Nor { ra, rs, rb, .. }
        | I::Xor { ra, rs, rb, .. }
        | I::Eqv { ra, rs, rb, .. }
        | I::Nand { ra, rs, rb, .. }
        | I::Slw { ra, rs, rb, .. }
        | I::Srw { ra, rs, rb, .. }
        | I::Sraw { ra, rs, rb, .. }
        | I::Srad { ra, rs, rb, .. }
        | I::Sld { ra, rs, rb, .. }
        | I::Srd { ra, rs, rb, .. }
        | I::Rlwnm { ra, rs, rb, .. }
        | I::Rldcl { ra, rs, rb, .. }
        | I::Rldcr { ra, rs, rb, .. } => (ra, gpr_bit(rs) | gpr_bit(rb)),
        I::Ori { ra, rs, .. }
        | I::Oris { ra, rs, .. }
        | I::Xori { ra, rs, .. }
        | I::Xoris { ra, rs, .. }
        | I::AndiDot { ra, rs, .. }
        | I::AndisDot { ra, rs, .. }
        | I::Extsh { ra, rs, .. }
        | I::Extsb { ra, rs, .. }
        | I::Extsw { ra, rs, .. }
        | I::Cntlzw { ra, rs, .. }
        | I::Cntlzd { ra, rs, .. }
        | I::Popcntb { ra, rs }
        | I::Srawi { ra, rs, .. }
        | I::Sradi { ra, rs, .. }
        | I::Rlwinm { ra, rs, .. }
        | I::RlwinmMask { ra, rs, .. }
        | I::Rldicl { ra, rs, .. }
        | I::Rldicr { ra, rs, .. }
        | I::Rldic { ra, rs, .. }
        | I::Mr { ra, rs }
        | I::Slwi { ra, rs, .. }
        | I::Srwi { ra, rs, .. }
        | I::Clrlwi { ra, rs, .. }
        | I::Clrldi { ra, rs, .. }
        | I::Sldi { ra, rs, .. }
        | I::Srdi { ra, rs, .. } => (ra, gpr_bit(rs)),
        I::Rlwimi { ra, rs, .. } | I::Rldimi { ra, rs, .. } => (ra, gpr_bit(rs) | gpr_bit(ra)),
        I::Lhau { ra, .. }
        | I::Lwzu { ra, .. }
        | I::Lbzu { ra, .. }
        | I::Lhzu { ra, .. }
        | I::Ldu { ra, .. }
        | I::Stwu { ra, .. }
        | I::Stdu { ra, .. }
        | I::Stbu { ra, .. }
        | I::Sthu { ra, .. }
        | I::Lfsu { ra, .. }
        | I::Lfdu { ra, .. }
        | I::Stfsu { ra, .. }
        | I::Stfdu { ra, .. } => (ra, gpr_bit(ra)),
        I::Lwzux { ra, rb, .. }
        | I::Lbzux { ra, rb, .. }
        | I::Lhzux { ra, rb, .. }
        | I::Ldux { ra, rb, .. }
        | I::Lhaux { ra, rb, .. }
        | I::Lwaux { ra, rb, .. }
        | I::Stdux { ra, rb, .. }
        | I::Sthux { ra, rb, .. }
        | I::Stwux { ra, rb, .. }
        | I::Stbux { ra, rb, .. }
        | I::Lfsux { ra, rb, .. }
        | I::Lfdux { ra, rb, .. }
        | I::Stfsux { ra, rb, .. }
        | I::Stfdux { ra, rb, .. } => (ra, gpr_bit(ra) | gpr_bit(rb)),
        _ => return None,
    })
}

/// Whether control never goes from `decoded` to the next word, for a
/// word that is not a branch. These words never fall through:
/// - `rfid` and `hrfid`;
/// - a trap that traps for all operand values.
///
/// The bound errs wide, so a word that causes an exception which a
/// handler can emulate keeps the path. A word that the PPE does not
/// implement is such a word.
///
/// An `rfid` with SRR0 at the next word falls through. The scan forgets
/// each constant there. That loses no named word, because no image read
/// shows a constant that crosses an `rfid`.
///
/// [PPC-Book3 p:119 s:Appendix G] `rfid` and `hrfid` are XL-form words with primary opcode 19 and extended opcodes 18 and 274.
/// [PPC-Book3 p:13 s:2.3] `rfid` and `hrfid` fetch the next instruction from SRR0 or HSRR0.
/// [OFW-4.93 lv2_kernel a:0x8000000000000720-0x8000000000000744] This `rfid` returns to the next word, which r5 names, and the words after it build no constant.
/// [CBE-Handbook p:738 s:A.2.4.1] The PPE does not implement `popcntb`.
/// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb`, `mcrxr` or another word that the PPE does not implement causes an illegal instruction exception.
/// [PPC-Book3 p:92 s:8.4] An `lq` with RT = RA invokes the illegal instruction error handler.
pub(super) fn never_falls_through(decoded: &PpuInstruction) -> bool {
    match *decoded {
        PpuInstruction::PpePrivileged { raw } => {
            matches!((raw >> 26, (raw >> 1) & 0x3FF), (19, 18 | 274))
        }
        PpuInstruction::Tw { to, ra, rb } | PpuInstruction::Td { to, ra, rb } => {
            traps_always(to, ra == rb)
        }
        PpuInstruction::Twi { to, .. } | PpuInstruction::Tdi { to, .. } => traps_always(to, false),
        _ => false,
    }
}

/// Whether a trap with the TO field `to` traps for all operand values.
///
/// `same_operands` is set when the trap compares a register with itself.
/// Two operands are equal, or else each comparison puts them in one
/// order. So the trap traps always when TO has the equal bit and one of
/// these is true:
/// - the operands are the same register;
/// - TO has both signed order bits;
/// - TO has both unsigned order bits.
///
/// [PPC-Book1 p:62 s:3.3.10] TO bits 0 to 4 select signed less than, signed greater than, equal, unsigned less than and unsigned greater than.
fn traps_always(to: u8, same_operands: bool) -> bool {
    let equal = to & 0b00100 != 0;
    let signed_orders = to & 0b11000 == 0b11000;
    let unsigned_orders = to & 0b00011 == 0b00011;
    equal && (same_operands || signed_orders || unsigned_orders)
}
