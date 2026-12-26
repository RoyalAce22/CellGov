use super::{
    opens_interrupts, table_entry, table_site, TableEntry, HYPERCALL_TABLE_ENTRIES,
    HYPERCALL_TABLE_SITES, INVALID_HYPERCALL_R3, LIVE_TABLE_FIRMWARE, LIVE_TABLE_HANDLERS,
};
use crate::lv1::status::{zero_extended, LV1_NOT_IMPLEMENTED};

#[test]
fn the_invalid_hypercall_r3_is_not_implemented_zero_extended() {
    assert_eq!(INVALID_HYPERCALL_R3, zero_extended(LV1_NOT_IMPLEMENTED));
    assert_eq!(INVALID_HYPERCALL_R3, 0x0000_0000_FFFF_FFEC);
}

#[test]
fn every_site_puts_the_invalid_function_0x1f0_past_set_table() {
    assert_eq!(HYPERCALL_TABLE_SITES.len(), 5);
    for site in HYPERCALL_TABLE_SITES {
        assert_eq!(
            site.invalid_function,
            site.set_table + 0x1F0,
            "{}",
            site.firmware
        );
    }
}

#[test]
fn the_sites_ascend_by_firmware_and_each_is_found_by_its_version() {
    let versions: Vec<&str> = HYPERCALL_TABLE_SITES.iter().map(|s| s.firmware).collect();
    assert_eq!(versions, ["1.94", "3.15", "3.41", "3.70", "4.93"]);
    assert_eq!(table_site("4.93").map(|s| s.table_base), Some(0x372D08));
    assert_eq!(table_site("1.50"), None);
}

#[test]
fn the_live_table_names_151_handlers_ascending_below_the_entry_count() {
    assert_eq!(LIVE_TABLE_HANDLERS.len(), 151);
    assert!(LIVE_TABLE_HANDLERS.windows(2).all(|w| w[0].0 < w[1].0));
    let last = LIVE_TABLE_HANDLERS.last().map(|(n, _)| u64::from(*n));
    assert!(last < Some(HYPERCALL_TABLE_ENTRIES));
}

#[test]
fn no_live_entry_is_problem_state_callable() {
    let mut entries = 0;
    for number in 0..HYPERCALL_TABLE_ENTRIES {
        let entry = table_entry(LIVE_TABLE_FIRMWARE, number).expect("an entry below 256");
        assert!(!entry.problem_state_callable(), "entry {number}");
        entries += 1;
    }
    assert_eq!(entries, 256);
}

#[test]
fn a_flagged_handler_is_problem_state_callable() {
    assert!(TableEntry::Handler(0x2EBD39).problem_state_callable());
    assert!(!TableEntry::Handler(0x2EBD38).problem_state_callable());
    assert!(!TableEntry::Invalid.problem_state_callable());
}

#[test]
fn the_lookup_gives_a_handler_an_invalid_entry_or_nothing() {
    assert_eq!(
        table_entry("4.93", 246),
        Some(TableEntry::Handler(0x308A08))
    );
    assert_eq!(table_entry("4.93", 14), Some(TableEntry::Invalid));
    assert_eq!(
        table_entry("4.93", 255),
        Some(TableEntry::Handler(0x2EBE34))
    );
    assert_eq!(table_entry("4.93", 256), None);
    assert_eq!(table_entry("3.70", 14), None);
}

#[test]
fn a_call_opens_the_interrupts_only_where_a_handler_with_a_window_runs() {
    // Each handler with the window sets `MSR[EE]`, such as the ones at
    // [OFW-4.93 lv1 a:0x2EB678-0x2EB680] and [OFW-4.93 lv1 a:0x2E8F88-0x2E8F90].
    // So do the service thunk of number 0 [OFW-4.93 lv1 a:0x2C8A78-0x2C8A80]
    // and the GPU handler of 228 [OFW-4.93 lv1 a:0x210380-0x210388]. The
    // handler of 233 has no window [OFW-4.93 lv1 a:0x2F7E08-0x2F7E48].
    let rows = [
        ("4.93", 0, false, true),
        ("4.93", 9, false, true),
        ("4.93", 9, true, false),
        ("4.93", 14, false, false),
        ("4.93", 69, false, true),
        ("4.93", 228, false, true),
        ("4.93", 233, false, false),
        ("4.93", 256, false, false),
        ("3.70", 9, false, false),
    ];
    for (firmware, number, problem_state, opens) in rows {
        assert_eq!(
            opens_interrupts(firmware, number, problem_state),
            opens,
            "{firmware} {number} problem state {problem_state}"
        );
    }
}

#[test]
fn the_live_table_holds_105_invalid_entries() {
    let invalid = (0..HYPERCALL_TABLE_ENTRIES)
        .filter(|n| table_entry(LIVE_TABLE_FIRMWARE, *n) == Some(TableEntry::Invalid))
        .count();
    assert_eq!(invalid, 105);
}
