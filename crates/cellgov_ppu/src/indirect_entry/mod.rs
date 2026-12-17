//! Bounds the words of an ELF that control can enter in a way other than
//! a direct branch or a fall-through.
//!
//! A word is in the bound when one of these can enter it:
//! - the start of execution, at the ELF entry;
//! - an interrupt, at a word whose real address is the address of an
//!   interrupt vector;
//! - an indirect branch (`bcctr`, `bclr`) or an `rfid`, at an address
//!   that the image names.
//!
//! The image names an address in these ways:
//! - a doubleword in the file bytes of a segment, such as a function
//!   descriptor or a TOC entry;
//! - a 32-bit word in the file bytes of a segment, which `lwz` extends
//!   with zeros and `lwa` extends with its sign into a complete address.
//!   The bound names both addresses;
//! - a constant that the code builds in a GPR on a path of fall-throughs
//!   and direct branches;
//! - an entry of a relative jump table: a 32-bit offset from the table's
//!   start. A table can start at the word after a `bcctr`, or where code
//!   reads with a named address as its base. 32-bit code reads at the
//!   low-order 32 bits of the base, and real-mode code reads at its real
//!   address.
//!
//! An indirect branch ignores bits 62 and 63 of its target. So for each
//! named address, the bound holds the word at the address with those
//! bits at 0.
//!
//! An `rfid` with MSR\[SF\] at 0 in the new MSR fetches from the
//! low-order 32 bits of SRR0. So for an `rfid` that can leave MSR\[IR\]
//! at 1, the bound holds a word for each SRR0 constant that the scan
//! knows. It holds the word that the `rfid` fetches under each MSR\[SF\]
//! that SRR1 can give. An SRR0 that the scan does not know can hold an
//! address that the image names. When SRR1 can also give MSR\[SF\] at 0,
//! the `rfid` is an unbounded 32-bit switch, as the next paragraph
//! states.
//!
//! An indirect branch in 32-bit mode, with MSR\[SF\] and MSR bit 1 at 0,
//! ignores the high-order 32 bits of its target. An `rfid` or `mtmsrd`
//! that can clear both bits starts 32-bit mode. A `bcctr` or `bclr` that
//! control can reach from such a start by fall-throughs and direct
//! branches can enter the word at the low-order 32 bits of each address
//! that it can reach in 64-bit mode. The bound keeps that word for each
//! named address, also when no segment holds the address itself.
//!
//! Real mode also ignores EA bits 0 and 1. So an indirect branch in real
//! mode can reach the word at the real address of a named address. The
//! bound keeps that word for these values:
//! - each doubleword and each 32-bit word of the file bytes;
//! - each constant that the code builds and that can escape, as
//!   `escape.rs` states.
//!
//! It keeps the word also when no segment holds the address itself. A
//! built constant that cannot escape keeps only its own word and the word
//! at its low-order 32 bits. For a jump table entry it keeps each word at
//! the real address of the target, whatever mode the `bcctr` runs in.
//!
//! A `bcctr` or a `bclr` in real mode with a target that the scan does
//! not hold can enter any such real-address word. So the flows take these
//! words as entries only after the scan finds such a branch. The words at
//! the low-order 32 bits of named addresses wait in the same way for a
//! branch in 32-bit mode. When the scan finds one, it runs again. A
//! branch whose targets the scan holds can also run in real mode, and
//! then enters the word at the real address of each target, or of the
//! low word of each target when MSR\[SF\] is 0. So the flows take each
//! such word of a target that the scan holds as an entry, whatever the
//! gate. A `bclr` in real mode that returns from
//! a call enters the word at each real address of its return point, so
//! the flows take each such word as an entry too.
//!
//! The scan cannot tell a code address from another value of the same
//! size. So each 32-bit word names an address, also a count or a flag
//! that only looks like the real address of a word of the code.
//!
//! A function reaches each word that control can get to from its first
//! word with r2 unchanged. After a word that writes r2, r2 holds the value
//! that the word wrote, and no TOC. On each word that a function reaches,
//! r2 can
//! hold the TOC that the function's descriptor gives. On a word that
//! functions with two different TOCs reach, r2 can hold each TOC that a
//! descriptor gives. The bound does not hold an address that the code
//! computes in another way, such as from a value it loads at run time.
//!
//! The scan also keeps these addresses:
//! - the target of each `bclr` whose LR holds a constant that a path of
//!   fall-throughs and direct branches builds;
//! - the target of each `bcctr` from each constant that a path to it
//!   leaves in CTR;
//! - each `bcctr` that a path reaches with a CTR that the scan cannot
//!   prove:
//!   - a CTR after a call;
//!   - a CTR after a decrement;
//!   - a CTR from a GPR that can hold a constant that the scan dropped;
//! - each `bclr` that a path reaches with an LR that can hold a constant
//!   the scan dropped, or a copy of a CTR that the scan cannot prove;
//! - each `rfid` that a path reaches with an SRR0 that can hold a
//!   constant the scan dropped, with MSR\[IR\] at 1 or at 0.
//!
//! [`CtrFlow`] gives the paths that bring CTR to a `bcctr`, and the paths
//! that bring a copy of CTR in LR to a `bclr`. An `mtlr` puts a copy into
//! LR, and an `mflr` copies it from LR into a GPR.
//!
//! The flow keeps a cell for each CR field, for XER\[CA\], for XER\[OV\]
//! and XER\[SO\], and one cell for the SPRs that it does not follow on
//! their own. A call passes these cells into its routine. A word that
//! sets a bit of XER or a CR field from a copy sets the cell of that bit
//! or field. A copy that comes out of a cell is one that the scan cannot
//! prove.
//!
//! The flow also keeps one mark for the FPRs, the VRs, FPSCR and VSCR. A
//! floating-point or vector load of a copy sets it. A floating-point or
//! vector store then writes a copy that the scan cannot prove.
//!
//! [`JoinFlow`] gives the constants that the paths to a branch target bring in the
//! GPRs and in LR. These limits apply to it:
//! - it does not follow a call into its routine;
//! - it keeps at most 16 constants of one register at a branch target,
//!   until it raises that bound as the next item states. When the
//!   paths bring more, it drops them and marks the register as one
//!   that can hold a constant the scan dropped. The image need not
//!   name a dropped constant. The mark moves with a copy of the
//!   register, also a copy into or out of SRR0, SRR1, CR or another
//!   SPR, and with a word that computes a value from the register. It
//!   also moves with a bit of XER or a CR field that a word sets from the
//!   register, into a word that reads that bit or field. A
//!   call keeps the marks of SRR0, SRR1, HSRR0 and HSRR1, and an `sc`
//!   clears those of SRR0 and SRR1. So the scan does not record a
//!   dropped constant that a store and a load move, or a dropped GPR or
//!   LR constant that a call takes into its routine;
//! - it joins the marks of SRR0, SRR1, HSRR0 and HSRR1 at each call,
//!   `bcctr`, `bclr`, `rfid` and `hrfid` into one carried mark. It joins
//!   that mark into these words, and runs again until the mark stops
//!   growing:
//!   - each word that an indirect branch, an `rfid` or an interrupt can
//!     enter;
//!   - the word after each call;
//!   - the target of each direct call;
//! - the mark records its origins: the branch target, the register and
//!   the number of constants that the paths brought there. When a
//!   `bcctr`, `bclr` or `rfid` can reach a dropped constant, the scan
//!   raises the bound at those origins to at most 64 constants and runs
//!   again;
//! - a mark whose drops dropped only TOCs that a descriptor gives, and
//!   that no word stepped, makes no `bcctr` or `bclr` lost. Each such TOC
//!   is a doubleword of the file bytes, so the bound names it. A word
//!   that steps the register, such as an `addi` that builds an address
//!   from r2, makes the mark lost again;
//! - a mark that each word on the way stepped only by adding one
//!   constant, such as the pointer of a loop, keeps a progression. Its
//!   values have the low-order bits that the constants of its drops
//!   share, up to the trailing zero bits of the step. When a run raises
//!   no more bounds, or the runs reach their limit, an `mtctr` or a
//!   `bclr` of such a mark names each word with those low-order bits,
//!   and is not lost. These make it lost again:
//!   - a second step, or any other step of the value;
//!   - a change of the CTR that it gives;
//!   - a value for which the scan keeps no constant and no mark, in the
//!     register or in a register that a word copied or stepped it from.
//!     Such a value can be a dropped constant that a word the scan does
//!     not follow stepped. These can bring one:
//!     - a path to a join word;
//!     - a word that an indirect branch, an `rfid` or an interrupt can
//!       enter;
//!     - the routine of a call;
//!     - an `sc`;
//!     - a word that the scan does not follow;
//! - a GPR whose drop is at the head of a counted loop, which the CTR
//!   gives a constant count, holds only the sums that the count allows.
//!   The drop holds the constants that the paths brought to the head,
//!   each plus the step of the loop up to N times. The add of the loop
//!   keeps the mark unstepped. An `mtctr` or a `bclr` of such a mark
//!   names the word at each of those values, and is not lost. A mark
//!   that enters the loop again keeps no step, and a word after the loop
//!   steps it as it steps any mark.
//!
//! A second scan finds where an `rfid`, `hrfid`, `mtmsr` or `mtmsrd` can
//! put control into real mode. It forgets each constant at a word that
//! control can enter other than by a fall-through, so a constant that it
//! keeps is the value on every path to the word. The scan does not follow
//! HSRR0 and HSRR1, so an `hrfid` can put control into real mode or into
//! 32-bit mode at any word.
//!
//! A hypercall site resolves only on the paths that this bound lets the
//! scan model. So the bound can hold too many words, and it must not
//! hold too few:
//! - a path of the hypercall walk ends at a word of the bound, and the
//!   site stays unresolved. So an extra word can cost a resolution,
//!   which is correct behaviour;
//! - a missing word is a defect, because a site can then resolve on a
//!   path that the scan does not model.
//!
//! For the same reason, a flow that drops a constant of a GPR, of LR or
//! of CTR must mark the register as lost. A store and a load, or a call,
//! can move a dropped constant without its mark, as the limits above
//! state. Each of those cases is a defect.
//!
//! The scan takes these only from the words in [`Reach`], the words that
//! control can reach:
//! - the constants;
//! - the CTR and LR targets;
//! - the lost targets;
//! - the relative jump tables after a `bcctr`;
//! - the switches.
//!
//! So a word that the bound misses as an entry also loses the constants
//! of the code that only that word reaches. This makes a missing word a
//! larger defect.
//!
//! Data that decodes as code can still add words to the bound, through
//! its doublewords and 32-bit words, or when control reaches it. Data
//! that decodes as code, or an extra word, can also bring more constants
//! of one register to a branch target than [`JoinFlow`] keeps. Then
//! [`JoinFlow`] can drop a constant that it keeps without them. On each
//! word that a function reaches, the bound takes r2 to hold a TOC that a
//! descriptor gives, or a constant that the paths to the word leave in
//! r2.
//!
//! [`CtrFlow`]: ctr_flow::CtrFlow
//! [`JoinFlow`]: join_flow::JoinFlow
//! [`Reach`]: reach::Reach

mod bound;
mod cells;
mod constants;
mod counted;
mod ctr_flow;
mod escape;
mod fp_vector;
mod join_flow;
mod lost;
mod msr_bits;
mod progression;
mod reach;
mod real_mode;
mod slot_set;
mod srr_restore;
mod stack_access;
mod stack_ref;
mod toc;

pub(crate) use bound::{
    indirect_entries, seam_windows, FileSegment, IndirectBound, LostOrigins, JUMP_TABLE_LIMIT,
};
pub(crate) use real_mode::real_mode_entries;

// The test modules take these names from this module's scope.
#[cfg(test)]
use std::collections::BTreeSet;

#[cfg(test)]
use cellgov_ps3_abi::format::elf::ppc64_function_descriptor as descriptor;
#[cfg(test)]
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_SF, SPR_SRR0, SPR_SRR1};

#[cfg(test)]
use crate::caller_census::CallerScanError;
#[cfg(test)]
use crate::hypercall_cfg::{Code, CodeSegment};
#[cfg(test)]
use crate::instruction::PpuInstruction;

#[cfg(test)]
#[path = "../tests/indirect_entry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_partial_constant_tests.rs"]
mod partial_constant_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_toc_tests.rs"]
mod toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_path_end_tests.rs"]
mod path_end_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_function_toc_tests.rs"]
mod function_toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_toc_candidate_tests.rs"]
mod toc_candidate_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_rfid_low_word_tests.rs"]
mod rfid_low_word_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_lost_srr_tests.rs"]
mod lost_srr_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_join_drop_tests.rs"]
mod join_drop_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_reach_tests.rs"]
mod reach_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_byte_load_tests.rs"]
mod byte_load_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_cells_console_tests.rs"]
mod cells_console_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_fp_vector_console_tests.rs"]
mod fp_vector_console_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_srr_carry_tests.rs"]
mod srr_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_real_rfid_lost_tests.rs"]
mod real_rfid_lost_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_mode32_direct_tests.rs"]
mod mode32_direct_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_hsrr_carry_tests.rs"]
mod hsrr_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_carry_order_tests.rs"]
mod carry_order_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_return_tests.rs"]
mod ctr_flow_return_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_enter_toc_tests.rs"]
mod enter_toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_mode32_alias_tests.rs"]
mod mode32_alias_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_join_marks_tests.rs"]
mod join_marks_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_join_stepped_slots_tests.rs"]
mod join_stepped_slots_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_hsrr_interrupt_carry_tests.rs"]
mod hsrr_interrupt_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_srr_interrupt_carry_tests.rs"]
mod srr_interrupt_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_segment_fall_through_tests.rs"]
mod segment_fall_through_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_real_mode32_tests.rs"]
mod real_mode32_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_seam_tests.rs"]
mod seam_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_counted_shape_tests.rs"]
mod counted_shape_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_hypercall_lr_tests.rs"]
mod hypercall_lr_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_hypercall_lr_console_tests.rs"]
mod hypercall_lr_console_tests;
