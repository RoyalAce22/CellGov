use super::*;
use crate::lv1::capture_support::peek_field;
use crate::lv1::spe::enable_logical_spe_handler;

fn captured(field: &str) -> u64 {
    peek_field(PHYSICAL_SPU_CAPTURE, "words.tsv", field)
}

fn console() -> &'static BootSpes {
    boot_spes("4.93").expect("the 4.93 boot parameters")
}

/// The words of the captured doublewords `<prefix>_0` to
/// `<prefix>_<count - 1>`, high word first.
fn captured_words(prefix: &str, count: usize) -> Vec<u64> {
    (0..count)
        .map(|at| captured(&format!("{prefix}_{at}")))
        .flat_map(|value| [value >> 32, value & 0xFFFF_FFFF])
        .collect()
}

/// The key that the four captured doublewords `<prefix>_0` to
/// `<prefix>_3` spell.
fn captured_key(prefix: &str) -> String {
    let bytes: Vec<u8> = (0..4)
        .flat_map(|at| captured(&format!("{prefix}_{at}")).to_be_bytes())
        .take_while(|&byte| byte != 0)
        .collect();
    String::from_utf8(bytes).expect("an ASCII key")
}

#[test]
fn the_boot_parameters_and_the_ring_are_the_consoles() {
    assert_eq!(captured_key("bp_base_key"), "be.0.bp_base");
    assert_eq!(console().mmio_base, captured("bp_base"));
    assert_eq!(captured_key("faultbm_key"), "be.0.spu.faultbm");
    assert_eq!(console().fault_bitmaps, captured("faultbm"));
    // lv1 takes the fault bitmaps unchanged when bit 31 of this parameter
    // is 1 [OFW-4.93 lv1 a:0x3B0604-0x3B0610].
    assert_eq!(captured_key("configure_key"), "sys.cellos.spu.configure");
    assert_ne!(captured("configure") & 0x8000_0000, 0);
    assert_eq!(PHYSICAL_SPU_ORDER.to_vec(), captured_words("order", 4));
}

#[test]
fn the_rule_gives_each_index_the_chip_spe_that_the_consoles_lv1_keeps() {
    let live = captured_words("chip_spes", 3);
    assert_eq!(live.len(), 6);
    let spus = enable_logical_spe_handler("4.93").expect("handler").spus;
    assert_eq!(spus, 6);
    for (index, &spe) in (0u64..).zip(&live) {
        assert_eq!(console().chip_spe(index), Some(spe), "index {index}");
    }
    // lv1's own SPE, whose state word is 2, takes the last index.
    let states = captured_words("spu_states", 4);
    assert_eq!(states[..7], [1, 1, 1, 1, 1, 1, 2]);
    assert_eq!(console().chip_spe(6), Some(4));
    assert_eq!(captured("spu_count"), 7);
    assert_eq!(console().chip_spe(7), None);
    assert_eq!(console().chip_spe(u64::MAX), None);
}

#[test]
fn each_area_starts_at_its_chip_spes_offset_from_the_mmio_base() {
    // The SPE starts of the chip's memory map [CBE-Handbook p:122 s:5.1].
    let areas = [
        0x200_0030_0000,
        0x200_0038_0000,
        0x200_0028_0000,
        0x200_0008_0000,
        0x200_0000_0000,
        0x200_0010_0000,
        0x200_0020_0000,
    ];
    for (index, area) in (0u64..).zip(areas) {
        assert_eq!(console().area(index), Some(area), "index {index}");
    }
    assert_eq!(console().area(7), None);
}

#[test]
fn the_ring_starts_after_the_first_kept_spe_and_skips_an_unusable_one() {
    // The loop at [OFW-4.93 lv1 a:0x3B0750-0x3B0774] finds the first kept
    // SPE, and the loop at [OFW-4.93 lv1 a:0x3B0790-0x3B07D4] gives the
    // indices.
    let spes = |fault_bitmaps| {
        let boot = BootSpes {
            fault_bitmaps,
            ..*console()
        };
        (0..=CHIP_SPES)
            .map_while(|index| boot.chip_spe(index))
            .collect::<Vec<_>>()
    };
    let cases: [(u64, &[u64]); 4] = [
        // No SPE is faulty, and lv1 keeps none.
        (0xFF_0000_0000, &[0, 2, 4, 6, 7, 5, 3, 1]),
        // lv1 keeps the last SPE of the ring, SPE 1.
        (0xBF_0000_0040, &[0, 2, 4, 6, 7, 5, 3, 1]),
        // lv1 keeps SPE 0, and SPE 7 is faulty.
        (0x7F_0000_0081, &[2, 4, 6, 5, 3, 1, 0]),
        // lv1 keeps SPEs 2 and 7.
        (0xDE_0000_0021, &[4, 6, 7, 5, 3, 1, 0, 2]),
    ];
    for (fault_bitmaps, expected) in cases {
        assert_eq!(spes(fault_bitmaps), expected, "{fault_bitmaps:#x}");
    }
}

#[test]
fn a_firmware_whose_rule_is_not_read_has_no_boot_parameters() {
    for firmware in ["4.92", "3.55", ""] {
        assert_eq!(boot_spes(firmware), None, "{firmware}");
    }
}

#[test]
fn the_consoles_lv1_runs_the_shipped_code_of_the_translation() {
    let path = cellgov_micro_suite::required_peek!(PHYSICAL_SPU_CAPTURE, "code.tsv");
    let text = std::fs::read_to_string(&path).expect("code.tsv");
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("first\tlast\tholds\tdoublewords\tagree\tstock")
    );
    let rows: Vec<Vec<&str>> = lines.map(|line| line.split('\t').collect()).collect();
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row[4..], ["yes", "identical"], "{row:?}");
    }
}
