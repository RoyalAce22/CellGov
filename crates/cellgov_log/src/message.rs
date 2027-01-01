//! The text of an event.

use cellgov_diag::{Event, Value};

use crate::gap::gap_line;

/// The text of `event`, with one more line for each of its rows.
pub fn message(event: &Event) -> String {
    let mut out = String::new();
    push_event(&mut out, event);
    out
}

fn push_event(out: &mut String, event: &Event) {
    push_words(out, event);
    for row in &event.rows {
        out.push('\n');
        push_event(out, row);
    }
}

/// Adds the words of `event`, with the value of the field in each place.
fn push_words(out: &mut String, event: &Event) {
    let mut rest = event.words;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let (brace, after) = rest[at..].split_at(1);
        // Two braces are the text of one.
        if let Some(after) = after.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        let (place, after) = after.split_once('}').unwrap_or((after, ""));
        let (name, form) = place.split_once(':').unwrap_or((place, ""));
        match event.field(name) {
            Some(value) => out.push_str(&shown(value, Form::of(form))),
            None => debug_assert!(false, "{}: no field {name}", event.name),
        }
        rest = after;
    }
    out.push_str(rest);
}

/// The part of a place after its colon, such as `>10`, `08x` or `.1`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Form {
    right: bool,
    zeros: bool,
    width: usize,
    precision: Option<usize>,
    hex: bool,
    quoted: bool,
}

impl Form {
    fn of(text: &str) -> Self {
        let mut form = Self::default();
        let mut rest = text;
        let take = |rest: &mut &str, mark: &str| {
            let after = rest.strip_prefix(mark);
            *rest = after.unwrap_or(rest);
            after.is_some()
        };
        form.right = take(&mut rest, ">");
        form.zeros = take(&mut rest, "0");
        form.width = take_number(&mut rest).unwrap_or(0);
        if take(&mut rest, ".") {
            form.precision = take_number(&mut rest);
        }
        form.hex = take(&mut rest, "x");
        form.quoted = take(&mut rest, "?");
        debug_assert!(rest.is_empty(), "the form {text:?} is not supported");
        form
    }
}

fn take_number(rest: &mut &str) -> Option<usize> {
    let end = rest.find(|c: char| !c.is_ascii_digit());
    let (digits, after) = rest.split_at(end.unwrap_or(rest.len()));
    *rest = after;
    digits.parse().ok()
}

/// `value` in `form`, as [`std::format!`] shows it. A gap has its whole line.
fn shown(value: &Value, form: Form) -> String {
    let (text, is_number) = match value {
        Value::Unsigned(n) if form.hex => (format!("{n:x}"), true),
        Value::Unsigned(n) => (n.to_string(), true),
        Value::Signed(n) => (n.to_string(), true),
        Value::Real(n) => match form.precision {
            Some(digits) => (format!("{n:.digits$}"), true),
            None => (n.to_string(), true),
        },
        Value::Flag(yes) => (yes.to_string(), false),
        Value::Text(text) if form.quoted => (format!("{text:?}"), false),
        Value::Text(text) => (text.to_string(), false),
        Value::Gap(gap) => (gap_line(gap), false),
    };
    let width = form.width;
    if form.zeros {
        format!("{text:0>width$}")
    } else if form.right || is_number {
        format!("{text:>width$}")
    } else {
        format!("{text:<width$}")
    }
}

#[cfg(test)]
#[path = "tests/message_tests.rs"]
mod tests;
