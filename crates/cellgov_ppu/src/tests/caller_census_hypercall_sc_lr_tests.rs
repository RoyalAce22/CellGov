use super::hypercall_constant_join_tests::{descriptor, mtctr, DESCRIPTORS};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word, Segment};
use super::hypercall_real_mode_switch_tests::{ori, shift_left, OUTSIDE};
use super::hypercall_tests::{li, KERNEL, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_SC_1};
use cellgov_ps3_abi::lv1::dispatch::{HRFID_EARLY_LR, HRFID_LR};

/// The kernel address of a window `li r11,80; nop; sc` that only the
/// caller's LR names.
const CALLED: u64 = KERNEL + 0x6000;

/// The TOC of the caller's descriptor.
const TOC: u64 = KERNEL + 0x1_8000;

/// The site of the caller, at its `sc`.
const CALLER_SC: u64 = OUTSIDE + 20;

/// A window `li r11,number; nop; sc` with its `nop` at `entered`.
fn window_at(entered: u64, number: i16) -> Segment {
    code(entered - 4, &[li(11, number), NOP, PPC_SC_1])
}

/// `li r5,1; rldicr r5,r5,63,0; ori r5,r5,low; mtlr r5`, which puts the
/// kernel address with the low bits `low` into LR.
fn lr_of(low: u64) -> [u32; 4] {
    [
        li(5, 1),
        shift_left(5, 63),
        ori(5, low),
        word(PpuInstruction::Mtlr { rs: 5 }),
    ]
}

/// The sites, with a caller at [`OUTSIDE`] that runs `lr_of` the `nop`
/// of the window at [`CALLED`], `li r11,75; sc`, then `tail`.
///
/// The windows at [`CALLED`], [`HRFID_EARLY_LR`] and [`HRFID_LR`] each
/// load a number into r11 before the `nop` that the caller can enter.
fn sites(tail: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut caller = lr_of(CALLED + 4 - KERNEL).to_vec();
    caller.extend([li(11, 75), PPC_SC_1]);
    caller.extend_from_slice(tail);
    let segments = [
        code(OUTSIDE, &caller),
        window_at(CALLED + 4, 80),
        window_at(HRFID_EARLY_LR, 78),
        window_at(HRFID_LR, 79),
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, TOC)),
    ];
    let mut sites = ordinals(0, &segments);
    sites.sort_unstable();
    sites
}

/// The sites when the caller's LR reaches only [`CALLED`]'s window, and
/// nothing reaches lv1's return addresses.
const CALLED_ONLY: [(u64, Option<u16>); 4] = [
    (HRFID_EARLY_LR + 4, Some(78)),
    (HRFID_LR + 4, Some(79)),
    (CALLER_SC, Some(75)),
    (CALLED + 8, None),
];

/// The sites when the caller's LR and both of lv1's return addresses
/// reach their windows.
const EVERY_RETURN: [(u64, Option<u16>); 4] = [
    (HRFID_EARLY_LR + 4, None),
    (HRFID_LR + 4, None),
    (CALLER_SC, Some(75)),
    (CALLED + 8, None),
];

/// lv1's return through `hrfid` leaves its own LR, at 0x0A9C or 0x1054
/// by the firmware. Its return past the table keeps the caller's LR. So a
/// `blr` after the `sc` can go to each of the three.
///
/// [OFW-4.93 lv1 a:0x1050] The return's last `bnel` writes LR = 0x1054.
/// [OFW-1.94 lv1 a:0x0A98] The return's last `bnel` writes LR = 0x0A9C.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_blr_after_a_hypercall_can_return_to_lv1s_lr_or_to_the_callers_lr() {
    assert_eq!(sites(&[PPC_BLR]), EVERY_RETURN);
}

/// An `mflr` after the `sc` copies each LR that the return can leave, so
/// a `bctr` to the copy can go to each of them.
///
/// [PPC-Book1 p:82 s:3.3.13] `mflr`, a form of `mfspr`, copies LR into RT.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_to_an_mflr_after_a_hypercall_can_go_to_lv1s_lr_or_to_the_callers_lr() {
    let bctr = word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    });
    let tail = [word(PpuInstruction::Mflr { rt: 3 }), mtctr(3), bctr];
    assert_eq!(sites(&tail), EVERY_RETURN);
}

/// An `mtlr` after the `sc` writes LR again, so the `blr` goes only where
/// the `mtlr` puts it.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` copies RS into LR.
#[test]
fn an_mtlr_after_a_hypercall_ends_the_lrs_of_its_return() {
    let tail = [word(PpuInstruction::Mtlr { rs: 5 }), PPC_BLR];
    assert_eq!(sites(&tail), CALLED_ONLY);
}

/// A routine entered with an LR that the scan does not know returns to
/// its caller. After its `sc`, its `blr` can also go to lv1's LR.
///
/// [OFW-4.93 lv1 a:0x1050] The return's last `bnel` writes LR = 0x1054.
/// [OFW-1.94 lv1 a:0x0A98] The return's last `bnel` writes LR = 0x0A9C.
#[test]
fn a_blr_after_a_hypercall_with_an_unknown_lr_can_go_to_lv1s_lr() {
    let segments = [
        code(OUTSIDE, &[li(11, 75), PPC_SC_1, PPC_BLR]),
        window_at(HRFID_EARLY_LR, 78),
        window_at(HRFID_LR, 79),
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, TOC)),
    ];
    let mut sites = ordinals(0, &segments);
    sites.sort_unstable();
    assert_eq!(
        sites,
        [
            (HRFID_EARLY_LR + 4, None),
            (HRFID_LR + 4, None),
            (OUTSIDE + 4, Some(75)),
        ]
    );
}
