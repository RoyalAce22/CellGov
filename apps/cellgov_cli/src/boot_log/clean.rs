//! Cleans the lines of a log for another person.
//!
//! A cleaner leaves out a line that it cannot check. It masks each number that
//! can be an identifier, also when nothing says that it is one. For that
//! reason, a copy can lose a harmless text. The log itself stays whole.

use std::borrow::Cow;

use runner_ps3::transcript::{redact, redact_identifiers, MASKED_HOST, MASKED_ID, MASKED_MAC};

use super::mask::{Mask, HEX, HOME, IDENTITY, OTHER, USER};
use super::record::{find_bytes, one_line};
use crate::guest_output::push_rendered;

/// The most bytes of a guest's line that a copy can have. CellGov chose this
/// limit. A line of text is shorter, and the search for paths in a line can
/// take a time with the square of its length.
const LINE_BYTES: usize = 8 << 10;

/// The digits of an IDPS and of a PSID in hexadecimal.
const ID_DIGITS: usize = 32;
/// The bytes of a MAC address.
const MAC_BYTES: usize = 6;
/// The fewest numbers in a row that count as the bytes of an identifier, if
/// they do not have the same count of digits. An IDPS has 16 bytes.
const LIST_BYTES: usize = 12;
/// The fewest digits of a row of words that do not have the same count of
/// digits. CellGov chose this limit: an IDPS starts with zeros, and its words
/// can lack them.
const UNEVEN_DIGITS: usize = 20;

/// Each mark that a copy can have, and what it stands for.
const MARKS: [(&str, &str); 11] = [
    (USER, "the name of a user"),
    (IDENTITY, "the value of --console-identity"),
    (
        MASKED_ID,
        "an identifier of a console, or the text after the word for one",
    ),
    (MASKED_MAC, "a MAC address"),
    (MASKED_HOST, "an IPv4 address"),
    (HEX, "numbers that can be an identifier"),
    (HOME, "the home directory"),
    ("<vfs>", "the directory that encloses the PS3 VFS root"),
    ("<cwd>", "the working directory"),
    ("<tmp>", "the temporary directory"),
    (OTHER, "the directories of another host path"),
];

/// How often a cleaner left something out, and how many bytes that was.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct LeftOut {
    places: u64,
    bytes: u64,
}

impl LeftOut {
    fn add(&mut self, bytes: u64) {
        self.places += 1;
        self.bytes = self.bytes.saturating_add(bytes);
    }

    /// The line that says what is left out, or `None` if nothing is.
    fn text(self, what: &str) -> Option<String> {
        let Self { places, bytes } = self;
        (places > 0).then(|| format!("left out  {what} ({places}), {bytes} bytes"))
    }
}

/// Cleans the lines of one run, and counts what it takes out.
#[derive(Debug)]
pub(super) struct Cleaner {
    mask: Mask,
    memory: LeftOut,
    lines: LeftOut,
    sequences: u64,
}

impl Cleaner {
    pub(super) fn new(mask: Mask) -> Self {
        Self {
            mask,
            memory: LeftOut::default(),
            lines: LeftOut::default(),
            sequences: 0,
        }
    }

    /// A line of `CellGov.log` for the copy.
    pub(super) fn report_line(&mut self, line: &[u8]) -> String {
        let text = self.checked(line);
        let Some((out, memory)) = text.and_then(|text| self.without_dumps(&text)) else {
            return self.leave_out_line(line);
        };
        for count in memory {
            self.memory.add(count);
        }
        out
    }

    /// `line` for the copy, and the count of bytes of each dump in it. `None`
    /// if the checks cannot read a part of `line`.
    fn without_dumps(&self, line: &str) -> Option<(String, Vec<u64>)> {
        // The paths in a report are masked already.
        let clean = |text: &str| {
            let numbers = |text: &str| mask_numbers(&redact_identifiers(text), Text::Report);
            Some(one_line(&self.without_users(text, numbers)?))
        };
        let mut out = String::with_capacity(line.len());
        let mut memory = Vec::new();
        let mut rest = line;
        while let Some(found) = find_bytes(rest) {
            out.push_str(&clean(found.before)?);
            out.push_str(&format!("<bytes {}: left out>", found.count));
            memory.push(found.count);
            rest = found.after.unwrap_or_default();
        }
        out.push_str(&clean(rest)?);
        Some((out, memory))
    }

    /// `text` as `check` cleans it, and with no name of a user.
    ///
    /// A name can be a part of an identifier or of the word for one, such as
    /// the user `11` or `mac`, and a name can have a number in it. The result
    /// is `None` if it matters which of the two is masked first, because the
    /// copy could then have a part of the other one.
    fn without_users(&self, text: &str, check: impl Fn(&str) -> String) -> Option<String> {
        let cleaned = self.mask.user_names(&check(text));
        let named = self.mask.user_names(text);
        (named == text || check(&named) == cleaned).then_some(cleaned)
    }

    /// A line of the guest's text for the copy.
    pub(super) fn guest_line(&mut self, line: &[u8]) -> String {
        let is_short = line.len() <= LINE_BYTES;
        let text = is_short.then(|| self.checked(line)).flatten();
        let text = text.and_then(|text| {
            let numbers = |text: &str| mask_numbers(&mask_after_word(&redact(text)), Text::Guest);
            self.without_users(&self.mask.directories(&text), numbers)
        });
        let Some(text) = text else {
            return self.leave_out_line(line);
        };
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            push_rendered(&mut out, byte);
        }
        out
    }

    /// The place of a line that is not in the copy.
    pub(super) fn leave_out_line(&mut self, line: &[u8]) -> String {
        self.lines.add(line.len() as u64);
        format!("<line of {} bytes: left out>", line.len())
    }

    /// `line` as text with a space for each terminal sequence, or `None` if the
    /// checks cannot read it.
    fn checked<'a>(&mut self, line: &'a [u8]) -> Option<Cow<'a, str>> {
        let (text, sequences) = without_sequences(std::str::from_utf8(line).ok()?);
        // A C string ends in a zero. A zero in the text can be a part of a
        // UTF-16 text or of a number that the guest prints as bytes.
        let inner = text.trim_matches('\0');
        if inner.contains(|c: char| c.is_control() && !"\t\r".contains(c)) {
            return None;
        }
        self.sequences += sequences;
        Some(text)
    }

    /// The lines that say what `body`, the cleaned lines, does not have.
    pub(super) fn summary(&self, body: &str) -> Vec<String> {
        let masked = MARKS.iter().filter_map(|(mark, meaning)| {
            let count = body.matches(mark).count();
            (count > 0).then(|| format!("masked    {mark} ({count}), {meaning}"))
        });
        let sequences = self.sequences;
        let left_out = [
            self.memory.text("dumps of guest memory"),
            self.lines.text("lines that CellGov cannot check"),
            (sequences > 0)
                .then(|| format!("left out  terminal codes, such as colors ({sequences})")),
        ];
        let mut lines: Vec<String> = masked.chain(left_out.into_iter().flatten()).collect();
        if lines.is_empty() {
            lines.push("masked    nothing".to_string());
        }
        lines
    }
}

/// `text` with a space in the place of each control sequence of a terminal,
/// and how many there were.
fn without_sequences(text: &str) -> (Cow<'_, str>, u64) {
    const START: &str = "\x1b[";
    let mut count = 0;
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, sequence)) = rest.split_once(START) {
        // The last byte of a sequence is the first one from `@` to `~`.
        let end = sequence.find(|c: char| !(' '..='?').contains(&c));
        let is_whole = |end: &usize| sequence[*end..].starts_with(|c| ('@'..='~').contains(&c));
        let Some(end) = end.filter(is_whole) else {
            // The escape stays, so the checks refuse the line.
            return (text.into(), 0);
        };
        out.push_str(before);
        out.push(' ');
        rest = &sequence[end + 1..];
        count += 1;
    }
    if count == 0 {
        return (text.into(), 0);
    }
    (Cow::Owned(out + rest), count)
}

/// `text` with [`MASKED_ID`] in the place of all that follows the first word
/// for an identifier, if a digit follows it.
///
/// A guest can print an identifier in a form that no other check knows.
fn mask_after_word(text: &str) -> String {
    // Each match is ASCII, so its place is the same in `text`.
    let lower = text.to_ascii_lowercase();
    let ids = ["idps", "psid"].iter().flat_map(|word| {
        let ends = lower.match_indices(word).map(|(at, word)| at + word.len());
        ends.collect::<Vec<_>>()
    });
    let macs = lower.match_indices("mac").filter_map(|(at, word)| {
        let after = &lower[at + word.len()..];
        let is_word = !lower[..at].ends_with(char::is_alphanumeric)
            && (after.starts_with("addr") || !after.starts_with(char::is_alphabetic));
        let is_mark = lower[..at].ends_with('<') && after.starts_with('>');
        (is_word && !is_mark).then_some(at + word.len())
    });
    let Some(end) = ids.chain(macs).min() else {
        return text.to_string();
    };
    if !text[end..].contains(char::is_numeric) {
        return text.to_string();
    }
    format!("{} {MASKED_ID}", &text[..end])
}

/// Where a text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Text {
    /// The report shows registers, addresses and the hashes of files, which
    /// the copy keeps.
    Report,
    Guest,
}

/// A hexadecimal number.
#[derive(Debug, Clone, Copy)]
struct Number {
    /// Where the number and its `0x` start.
    start: usize,
    digits_at: usize,
    end: usize,
}

impl Number {
    fn digits(&self) -> usize {
        self.end - self.digits_at
    }

    fn is_decimal_byte(&self, text: &str) -> bool {
        self.start == self.digits_at && text[self.digits_at..self.end].parse::<u8>().is_ok()
    }
}

/// `text` with [`HEX`] in the place of each number and each row of numbers that
/// can be an identifier.
fn mask_numbers(text: &str, from: Text) -> String {
    replace_spans(text, id_spans(text, from))
}

/// Where in `text` the numbers are that can be an identifier. Two spans can
/// overlap.
fn id_spans(text: &str, from: Text) -> Vec<(usize, usize)> {
    let numbers = numbers(text);
    let mut spans: Vec<(usize, usize)> = Vec::new();
    // A MAC address with no leading zeros, such as `2:11:22:33:4:55`.
    let colons = numbers
        .chunk_by(|a, b| &text[a.end..b.start] == ":" && [a, b].iter().all(|n| n.digits() <= 2));
    spans.extend(colons.filter(|row| row.len() >= MAC_BYTES).filter_map(span));
    for row in rows(text, &numbers) {
        let same = row.chunk_by(|a, b| a.digits() == b.digits());
        let same =
            same.filter(|row| can_be_id(row, from) || from == Text::Guest && is_mac(text, row));
        spans.extend(same.filter_map(span));
        let bytes = row.chunk_by(|a, b| {
            let is_list = text[a.end..b.start].contains(',');
            [a, b].iter().all(|n| n.digits() <= 2)
                || is_list && [a, b].iter().all(|n| n.is_decimal_byte(text))
        });
        spans.extend(bytes.filter(|row| row.len() >= LIST_BYTES).filter_map(span));
        if from == Text::Guest && is_uneven_id(row) {
            spans.extend(span(row));
        }
    }
    if from == Text::Guest {
        for (start, end) in &mut spans {
            if has_text_column(&text[*start..*end], &text[*end..]) {
                *end = text.len();
            }
        }
    }
    spans
}

/// `text` with [`HEX`] in the place of each of `spans`. Spans that overlap give
/// one mark.
fn replace_spans(text: &str, mut spans: Vec<(usize, usize)>) -> String {
    spans.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in spans {
        if start >= at {
            out.push_str(&text[at..start]);
            out.push_str(HEX);
        }
        at = at.max(end);
    }
    out.push_str(&text[at..]);
    out
}

fn span(row: &[Number]) -> Option<(usize, usize)> {
    Some((row.first()?.start, row.last()?.end))
}

/// Whether `row`, numbers with the same count of digits, can be an identifier.
fn can_be_id(row: &[Number], from: Text) -> bool {
    let digits = row.first().map_or(0, Number::digits);
    if digits == 2 {
        return row.len() >= MAC_BYTES;
    }
    match from {
        // The hash of a file has more digits.
        Text::Report => digits == ID_DIGITS,
        Text::Guest => digits == 2 * MAC_BYTES || digits >= 4 && digits * row.len() >= ID_DIGITS,
    }
}

/// Whether `row`, numbers with the same count of digits, has the form
/// `0211.2233.4455` or `021122-334455` of a MAC address.
fn is_mac(text: &str, row: &[Number]) -> bool {
    let digits = row.first().map_or(0, Number::digits);
    let mut gaps = row.windows(2).map(|pair| match pair {
        [a, b] => &text[a.end..b.start],
        _ => "",
    });
    digits >= 4
        && digits * row.len() == 2 * MAC_BYTES
        && gaps.all(|gap| [".", "-", ":"].contains(&gap))
}

/// Whether `row` can be the words of an identifier with no leading zeros, or
/// words with other counts of digits, such as `0x100850009 0x1C2F2E0B9C8D7E6F`.
///
/// Four words of 32 bits of an IDPS can have as few digits as
/// [`UNEVEN_DIGITS`].
fn is_uneven_id(row: &[Number]) -> bool {
    let first = row.first().map_or(0, Number::digits);
    let is_even = row.len() > 1 && row.iter().all(|n| n.digits() == first);
    let has_word = row.iter().any(|n| n.digits() >= 8);
    !is_even && has_word && row.iter().map(Number::digits).sum::<usize>() >= UNEVEN_DIGITS
}

/// Whether `after`, the text after the masked numbers `row`, can show the same
/// bytes as letters. The lines of a dump have such a column.
fn has_text_column(row: &str, after: &str) -> bool {
    let digits = row.bytes().filter(u8::is_ascii_hexdigit).count();
    digits >= ID_DIGITS / 2
        && ["  ", "\t", "|", " |"]
            .iter()
            .any(|gap| after.starts_with(gap))
}

/// The rows of `numbers`: the ones with only common separators between them, and
/// the ones with the same marks between each two, such as `02.11.22`. A list of
/// fractions such as `10.25, 33.50` is no row of the second kind.
fn rows<'a>(text: &str, numbers: &'a [Number]) -> Vec<&'a [Number]> {
    let mut rows: Vec<&[Number]> = numbers.chunk_by(|a, b| follows(text, a, b)).collect();
    let pairs = numbers.iter().zip(numbers.iter().skip(1));
    let gaps: Vec<&str> = pairs.map(|(a, b)| &text[a.end..b.start]).collect();
    let mut at = 0;
    for same in gaps.chunk_by(|a, b| a == b) {
        // The longest one is `", "`.
        let is_mark = |gap: &&str| gap.len() <= 4 && !gap.contains(char::is_alphanumeric);
        if same.first().is_some_and(is_mark) {
            rows.extend(numbers.get(at..=at + same.len()));
        }
        at += same.len();
    }
    rows
}

/// Whether only a short separator stands between the numbers `a` and `b`.
fn follows(text: &str, a: &Number, b: &Number) -> bool {
    let between = &text[a.end..b.start];
    between.len() <= 3 && between.chars().all(|c| " \t,:;-".contains(c))
}

/// The hexadecimal numbers of `text`: each whole word of digits, also after
/// `0x` or `\x`, and each longer word's part with the digits of an identifier.
/// Only a letter or a digit makes a word longer.
fn numbers(text: &str) -> Vec<Number> {
    let bytes = text.as_bytes();
    let goes_on_before = |at: usize| {
        let before = text.get(..at);
        before.is_some_and(|before| before.ends_with(char::is_alphanumeric))
    };
    let goes_on_at = |at: usize| {
        let after = text.get(at..);
        after.is_some_and(|after| after.starts_with(char::is_alphanumeric))
    };
    let mut numbers = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let has_prefix = matches!(bytes.get(at..at + 2), Some(b"0x" | b"0X" | b"\\x"));
        let digits_at = if has_prefix { at + 2 } else { at };
        let rest = &bytes[digits_at..];
        let count = rest.iter().take_while(|b| b.is_ascii_hexdigit()).count();
        let end = digits_at + count;
        let is_word = (!goes_on_before(start) || bytes[start] == b'\\') && !goes_on_at(end);
        if count > 0 && (is_word || count >= ID_DIGITS) {
            numbers.push(Number {
                start,
                digits_at,
                end,
            });
        }
        at = end.max(start + 1);
    }
    numbers
}

#[cfg(test)]
#[path = "tests/clean_tests.rs"]
mod tests;
