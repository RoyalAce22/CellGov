use super::*;
use crate::lv1::capture_support::hex;

/// The rows of the capture's `state.tsv`, each split into its cells.
fn captured_state() -> Vec<Vec<String>> {
    let path = cellgov_micro_suite::required_peek!(RTC_STATE_CAPTURE, "state.tsv");
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("address\treads\tagree\tdoubleword"),
        "{name}: header"
    );
    lines
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

#[test]
fn the_reference_console_holds_the_4_93_globals_that_the_model_reads() {
    let handler = get_rtc_handler("4.93").expect("the 4.93 handler");
    let rows = captured_state();
    let words: Vec<(u64, u64)> = rows
        .iter()
        .map(|row| {
            assert_eq!((row[1].as_str(), row[2].as_str()), ("2", "yes"), "{row:?}");
            (hex(&row[0]), hex(&row[3]))
        })
        .collect();
    assert_eq!(
        words,
        [
            (
                u64::from(handler.protocol_version),
                GET_RTC_PROTOCOL_VERSION
            ),
            (u64::from(handler.time_base_clock), LV1_TIME_BASE_CLOCK),
        ]
    );
    // Each listed firmware needs a capture read here.
    assert_eq!(GET_RTC_HANDLERS.len(), 1);
    assert_eq!(get_rtc_handler("4.92"), None);
}

#[test]
fn the_millisecond_clock_steps_each_79800_time_base_ticks() {
    for (time_base, ms) in [
        (0, 0),
        (79_799, 0),
        (79_800, 1),
        (100 * 79_800 - 1, GET_RTC_KEPT_MS),
        (100 * 79_800, GET_RTC_KEPT_MS + 1),
        ((1 << 63) - 1, 115_581_103_218_731),
        // lv1's divide is signed: 2^63 is -2^63, and the quotient keeps the sign.
        (1 << 63, 0xFFFF_96E1_2D66_5FD5),
        (u64::MAX, 0),
    ] {
        assert_eq!(lv1_milliseconds(time_base), ms, "time base {time_base}");
    }
}

#[test]
fn the_clock_word_counts_whole_seconds_in_32_bits() {
    // The word at time base 0 is CellGov's choice. Linux gives the unit
    // (`struct os_area_params` in `arch/powerpc/platforms/ps3/os-area.c`).
    for (time_base, word) in [
        (0, 0),
        (79_799_999, 0),
        (79_800_000, 1),
        (3600 * 79_800_000 + 1, 3600),
        ((1 << 32) * 79_800_000 - 1, u32::MAX),
        ((1 << 32) * 79_800_000, 0),
    ] {
        assert_eq!(clock_word(time_base), word, "time base {time_base}");
    }
}
