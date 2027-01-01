use cellgov_diag::event;

use super::*;

/// Builds the event of the words and the fields, and the text that `format!`
/// gives them.
macro_rules! both_ways {
    ($words:literal $(, $field:ident = $value:expr)*) => {
        (event!("test", $words $(, $field = $value)*), format!($words $(, $field = $value)*))
    };
}

#[test]
fn an_event_has_the_text_that_format_gives_its_words() {
    let rows = [
        both_ways!("no field"),
        both_ways!("{{a}} {a}", a = 7_u8),
        both_ways!("{a}, {b}: {a}", a = "one", b = String::from("two")),
        both_ways!("0x{a:x} 0x{a:08x} 0x{a:02x}", a = 0xABCD_u32),
        both_ways!("[{a:>4}] [{a:4}] [{a:04}]", a = 12_usize),
        both_ways!("[{a:>4}] [{a:4}]", a = "ab"),
        both_ways!("{a} {b:.1}% {b:.2} {b}", a = -3_i32, b = 12.345_f64),
        both_ways!("{a:?} {a} {b}", a = "a \"b\"\\", b = true),
        both_ways!("{a}", a = u64::MAX),
        both_ways!("{a} after", a = "{b}"),
    ];
    for (event, text) in rows {
        assert_eq!(message(&event), text, "{}", event.words);
    }
}

#[test]
fn each_row_of_an_event_is_a_further_line() {
    let row = |n: u64| event!("row", "  {n}x", n);
    let table = event!("table", "table: {n}", n = 2_u64).with_rows([row(5), row(6)]);
    assert_eq!(message(&table), "table: 2\n  5x\n  6x");
}
