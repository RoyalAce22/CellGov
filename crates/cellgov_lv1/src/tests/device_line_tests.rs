//! The route from register file lines to device interrupt ids.

use cellgov_mem::{DmaView, GuestMemory, Line, RegisterStore, RegisterWord};

use super::*;

const FIRST: u64 = 0x0100_0000;
const SECOND: u64 = 0x0100_0004;
const INTERRUPT: u64 = 16;

const HIGH: RegisterWord = RegisterWord { value: 1, known: 1 };
const LOW: RegisterWord = RegisterWord { value: 0, known: 1 };

fn no_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn bit_0(words: &[RegisterWord]) -> Line {
    match words {
        [word] if word.known & 1 == 0 => Line::Unknown,
        [word] if word.value & 1 == 1 => Line::High,
        _ => Line::Low,
    }
}

/// Storage with a one-word register file at [`FIRST`] and at [`SECOND`].
fn storage(first: RegisterWord, second: RegisterWord) -> GuestMemory {
    let mut storage = GuestMemory::new(0x1000);
    storage
        .declare_unmodelled(FIRST, 0x1000)
        .expect("the device page");
    for file in [(FIRST, first), (SECOND, second)] {
        storage
            .declare_registers_with_line(&[file], 0, no_store, None, bit_0)
            .expect("the register file");
    }
    storage
}

fn shared() -> DeviceLines {
    let mut lines = DeviceLines::default();
    lines.route(FIRST, INTERRUPT);
    lines.route(SECOND, INTERRUPT);
    lines
}

#[test]
fn a_shared_interrupt_is_high_when_one_line_is_high() {
    let unknown = RegisterWord::UNKNOWN;
    assert_eq!(
        shared().line_of(INTERRUPT, &storage(unknown, HIGH)),
        Some(Line::High)
    );
    assert_eq!(
        shared().line_of(INTERRUPT, &storage(HIGH, unknown)),
        Some(Line::High)
    );
}

#[test]
fn a_shared_interrupt_is_unknown_when_no_line_is_high_and_one_is_unknown() {
    assert_eq!(
        shared().line_of(INTERRUPT, &storage(LOW, RegisterWord::UNKNOWN)),
        Some(Line::Unknown)
    );
    assert_eq!(
        shared().line_of(INTERRUPT, &storage(RegisterWord::UNKNOWN, LOW)),
        Some(Line::Unknown)
    );
}

#[test]
fn a_shared_interrupt_is_low_when_each_line_is_low() {
    assert_eq!(
        shared().line_of(INTERRUPT, &storage(LOW, LOW)),
        Some(Line::Low)
    );
}

#[test]
fn a_route_whose_base_names_no_register_file_gives_no_line() {
    let mut lines = DeviceLines::default();
    lines.route(FIRST + 0x100, INTERRUPT);
    let storage = storage(HIGH, HIGH);
    assert_eq!(lines.sample(&storage), Vec::new());
    assert_eq!(lines.line_of(INTERRUPT, &storage), None);
}

#[test]
fn a_given_level_goes_before_the_register_file_and_adds_no_line() {
    let mut lines = DeviceLines::default();
    lines.route(FIRST, INTERRUPT);
    lines.route(SECOND, 17);
    let storage = storage(HIGH, HIGH);
    let earlier = lines.with_levels(vec![(INTERRUPT, Line::Low), (18, Line::High)]);
    assert_eq!(
        earlier.sample(&storage),
        vec![(INTERRUPT, Line::Low), (17, Line::High)]
    );
    assert_eq!(earlier.line_of(INTERRUPT, &storage), Some(Line::Low));
    assert_eq!(lines.line_of(INTERRUPT, &storage), Some(Line::High));
}

#[test]
fn a_register_file_with_no_route_gives_no_line() {
    let mut lines = DeviceLines::default();
    lines.route(FIRST, INTERRUPT);
    let storage = storage(LOW, HIGH);
    assert_eq!(lines.sample(&storage), vec![(INTERRUPT, Line::Low)]);
    assert_eq!(lines.line_of(INTERRUPT, &storage), Some(Line::Low));
}

#[test]
fn the_sample_lists_the_lines_in_the_order_of_each_files_lowest_address() {
    const THIRD: u64 = 0x0100_0008;
    // Each row: the words at FIRST and SECOND, the word of a file at THIRD
    // when the row has one, the routes in the order made, and the sample.
    // The sample lists a shared interrupt once, at the place of its first file.
    type Row = (
        &'static str,
        [RegisterWord; 2],
        Option<RegisterWord>,
        &'static [(u64, u64)],
        &'static [(u64, Line)],
    );
    let rows: [Row; 2] = [
        (
            "one file to each interrupt",
            [LOW, HIGH],
            None,
            &[(SECOND, 5), (FIRST, INTERRUPT)],
            &[(INTERRUPT, Line::Low), (5, Line::High)],
        ),
        (
            "two files to one interrupt, around another's",
            [RegisterWord::UNKNOWN, LOW],
            Some(HIGH),
            &[
                (FIRST, INTERRUPT),
                (SECOND, INTERRUPT),
                (SECOND, 5),
                (THIRD, INTERRUPT),
            ],
            &[(INTERRUPT, Line::High), (5, Line::Low)],
        ),
    ];
    for (row, [first, second], third, routes, expected) in rows {
        let mut storage = storage(first, second);
        if let Some(word) = third {
            storage
                .declare_registers_with_line(&[(THIRD, word)], 0, no_store, None, bit_0)
                .expect("the third register file");
        }
        let mut lines = DeviceLines::default();
        for &(base, interrupt) in routes {
            lines.route(base, interrupt);
        }
        assert_eq!(lines.sample(&storage), expected, "{row}");
    }
}

#[test]
fn a_second_route_of_one_base_replaces_the_first() {
    let mut lines = DeviceLines::default();
    lines.route(FIRST, INTERRUPT);
    lines.route(FIRST, 17);
    let storage = storage(HIGH, HIGH);
    assert_eq!(lines.sample(&storage), vec![(17, Line::High)]);
    assert_eq!(lines.line_of(INTERRUPT, &storage), None);
}

#[test]
fn a_route_makes_the_lines_not_empty() {
    let mut lines = DeviceLines::default();
    assert!(lines.is_empty());
    lines.route(FIRST, INTERRUPT);
    assert!(!lines.is_empty());
}
