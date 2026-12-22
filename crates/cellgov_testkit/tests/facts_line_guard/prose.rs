//! Locates Rust comments and Markdown prose.

use std::collections::BTreeSet;
use std::ops::Range;

use cellgov_facts_archive::tag_mentions;
use proc_macro2::{LexError, TokenStream, TokenTree};

struct Comment<'a> {
    line: usize,
    start: usize,
    text: &'a str,
}

fn rust_whitespace(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200e}' | '\u{200f}')
}

/// Returns each Rust comment with its starting line number.
fn rust_comments(source: &str) -> Result<Vec<Comment<'_>>, LexError> {
    let tokens = source.parse::<TokenStream>()?;
    let offsets: Vec<_> = source.match_indices('\n').map(|(at, _)| at).collect();
    let line_at = |at| offsets.partition_point(|offset| *offset < at) + 1;
    let mut comments = Vec::new();
    let mut previous = source
        .strip_prefix('\u{feff}')
        .map_or(0, |body| source.len() - body.len());
    let mut visit = |range: Range<usize>, docs: bool| {
        if range.start < previous {
            return;
        }
        let mut gap = source[previous..range.start].trim_start_matches(rust_whitespace);
        while !gap.is_empty() {
            let end = if gap.starts_with("//") {
                gap.find('\n').unwrap_or(gap.len())
            } else if let Some(body) = gap.strip_prefix("/*") {
                2 + block_end(body)
            } else {
                break;
            };
            let start = range.start - gap.len();
            comments.push(Comment {
                line: line_at(start),
                start,
                text: gap[..end].trim_end_matches('\r'),
            });
            gap = gap[end..].trim_start_matches(rust_whitespace);
        }
        if docs {
            comments.push(Comment {
                line: line_at(range.start),
                start: range.start,
                text: &source[range.clone()],
            });
        }
        previous = range.end;
    };
    visit_tokens(source, tokens, &mut visit);
    visit(source.len()..source.len(), false);
    Ok(comments)
}

fn block_end(mut body: &str) -> usize {
    let length = body.len();
    let mut depth = 1;
    while let Some(at) = body.find(['/', '*']) {
        body = &body[at..];
        if body.starts_with("*/") {
            depth -= 1;
            if depth == 0 {
                return length - body.len() + 2;
            }
            body = &body[2..];
        } else {
            let nested = body.starts_with("/*");
            depth += usize::from(nested);
            body = &body[1 + usize::from(nested)..];
        }
    }
    unreachable!("the Rust tokenizer accepted the block comment")
}

fn line_marker(comment: &str) -> &str {
    if comment.starts_with("//!") || (comment.starts_with("///") && !comment.starts_with("////")) {
        &comment[..3]
    } else if comment.starts_with("//") {
        &comment[..2]
    } else {
        ""
    }
}

fn without_padding(text: &str) -> &str {
    text.strip_prefix(' ').unwrap_or(text)
}

fn block_text(comment: &str) -> (bool, Vec<&str>) {
    let doc = comment.starts_with("/*!")
        || (comment.starts_with("/**") && !comment.starts_with("/***") && comment != "/**/");
    let start = if doc { 3 } else { 2 };
    let mut lines = comment[start..comment.len() - 2].lines();
    let first = lines.next().map(without_padding);
    let rest = lines.map(|text| {
        let trimmed = text.trim_start();
        if trimmed == "*" {
            ""
        } else {
            trimmed.strip_prefix("* ").unwrap_or(text)
        }
    });
    (doc, first.into_iter().chain(rest).collect())
}

/// Removes comment markers and groups consecutive lines of the same comment style.
pub fn rust_regions<'a>(
    source: &'a str,
    mut visit: impl FnMut(usize, bool, &[&'a str]),
) -> Result<(), LexError> {
    let comments = rust_comments(source)?;
    for group in comments.chunk_by(|a, b| {
        let marker = line_marker(a.text);
        !marker.is_empty()
            && a.line + 1 == b.line
            && marker == line_marker(b.text)
            && source[a.start + a.text.len()..b.start]
                .trim_matches(rust_whitespace)
                .is_empty()
    }) {
        let first = &group[0];
        let marker = line_marker(first.text);
        if marker.is_empty() {
            let (doc, lines) = block_text(first.text);
            visit(first.line, doc, &lines);
        } else {
            let lines: Vec<_> = group
                .iter()
                .map(|comment| without_padding(&comment.text[marker.len()..]))
                .collect();
            visit(first.line, marker.len() == 3, &lines);
        }
    }
    Ok(())
}

fn visit_tokens(source: &str, tokens: TokenStream, visit: &mut impl FnMut(Range<usize>, bool)) {
    for token in tokens {
        let range = token.span().byte_range();
        let text = &source[range.clone()];
        if text.starts_with("//") || text.starts_with("/*") {
            // The tokenizer assigns the full doc comment to its synthetic attribute tokens.
            visit(range, true);
        } else if let TokenTree::Group(group) = token {
            visit(group.span_open().byte_range(), false);
            visit_tokens(source, group.stream(), visit);
            visit(group.span_close().byte_range(), false);
        } else {
            visit(range, false);
        }
    }
}

enum Container {
    Quote,
    List(usize),
}

fn markdown_margin(line: &str) -> Option<&str> {
    let text = line.trim_start_matches(' ');
    (line.len() - text.len() <= 3 && !text.starts_with('\t')).then_some(text)
}

fn quote_body(line: &str) -> Option<&str> {
    let rest = markdown_margin(line)?.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn list_body(line: &str) -> Option<&str> {
    let rest = markdown_margin(line)?;
    let after = rest.strip_prefix(['-', '*', '+']).or_else(|| {
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if !(1..=9).contains(&(rest.len() - digits.len())) {
            return None;
        }
        digits.strip_prefix(['.', ')'])
    })?;
    after.starts_with([' ', '\t']).then(|| after.trim_start())
}

#[derive(Default)]
struct Markdown {
    containers: Vec<Container>,
    fence: Option<Fence>,
    region: usize,
}

struct Fence {
    marker: char,
    width: usize,
    kind: Option<MarkdownKind>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MarkdownKind {
    Prose,
    PlainExample,
    RustExample,
    UnlabelledExample,
}

fn fence_kind(info: &str, rustdoc: bool) -> Option<MarkdownKind> {
    let info = info.trim();
    if info.is_empty() && !rustdoc {
        return Some(MarkdownKind::UnlabelledExample);
    }
    let language = info.split([',', ' ', '\t']).next();
    if matches!(language, Some("text" | "plaintext")) {
        return Some(MarkdownKind::PlainExample);
    }
    let rust = info.is_empty()
        || language == Some("rust")
        || (rustdoc
            && info.split(',').all(|attribute| {
                let attribute = attribute.trim();
                matches!(
                    attribute,
                    "compile_fail" | "ignore" | "no_run" | "should_panic"
                ) || attribute.starts_with("edition")
            }));
    rust.then_some(MarkdownKind::RustExample)
}

impl Markdown {
    fn body<'a>(&mut self, mut line: &'a str) -> &'a str {
        for (index, container) in self.containers.iter().enumerate() {
            let next = match container {
                Container::Quote => quote_body(line),
                Container::List(_) if line.trim().is_empty() => return "",
                Container::List(indent) => line
                    .get(..*indent)
                    .filter(|prefix| prefix.trim().is_empty())
                    .map(|_| &line[*indent..]),
            };
            let Some(rest) = next else {
                self.containers.truncate(index);
                self.fence = None;
                self.region += 1;
                break;
            };
            line = rest;
        }
        // Within a fence, quote and list markers are part of the example.
        while self.fence.is_none() {
            if let Some(rest) = quote_body(line) {
                self.containers.push(Container::Quote);
                line = rest;
            } else if let Some(rest) = list_body(line) {
                self.containers
                    .push(Container::List(line.len() - rest.len()));
                line = rest;
            } else {
                break;
            }
            self.region += 1;
        }
        line
    }

    fn classify<'a>(&mut self, line: &'a str, rustdoc: bool) -> Option<(MarkdownKind, &'a str)> {
        let body = self.body(line);
        let text = markdown_margin(body).unwrap_or_default();
        let marker = text.chars().next().unwrap_or(' ');
        let rest = text.trim_start_matches(marker);
        let width = text.len() - rest.len();
        if let Some(open) = &self.fence {
            if marker == open.marker && width >= open.width && rest.trim().is_empty() {
                self.fence = None;
                return None;
            }
            return open.kind.map(|kind| (kind, body));
        }
        if width >= 3 && (marker == '~' || (marker == '`' && !rest.contains('`'))) {
            self.fence = Some(Fence {
                marker,
                width,
                kind: fence_kind(rest, rustdoc),
            });
            return None;
        }
        (!text.is_empty()).then_some((MarkdownKind::Prose, text))
    }
}

/// Groups adjacent Markdown lines by container and separates examples from prose.
pub fn markdown_regions<'a>(
    first: usize,
    lines: impl IntoIterator<Item = &'a str>,
    rustdoc: bool,
    mut visit: impl FnMut(MarkdownKind, &[(usize, &'a str)]),
) {
    let mut markdown = Markdown::default();
    let mut previous = None;
    let mut group = Vec::new();
    for (offset, line) in lines.into_iter().enumerate() {
        let kind = markdown.classify(line, rustdoc);
        let current = kind.map(|(kind, _)| (kind, markdown.region));
        if current != previous {
            if let Some((kind, _)) = previous {
                visit(kind, &group);
                group.clear();
            }
            previous = current;
        }
        if let Some((_, text)) = kind {
            group.push((first + offset, text));
        }
    }
    if let Some((kind, _)) = previous {
        visit(kind, &group);
    }
}

/// Joins soft breaks as spaces and reports each tag on the line that contains its name.
pub fn markdown_tags<'a>(
    lines: &[(usize, &'a str)],
    list_lines: &BTreeSet<usize>,
) -> Vec<(usize, &'a str)> {
    let mut tags = Vec::new();
    for paragraph in lines.split(|(number, _)| list_lines.contains(number)) {
        let mut text = String::new();
        let mut starts = Vec::new();
        for &(_, line) in paragraph {
            starts.push(text.len());
            text.push_str(line);
            text.push(' ');
        }
        for tag in tag_mentions(&text) {
            // A tag borrows a contiguous part of one line. Its name cannot contain a space.
            let offset = tag.as_ptr().addr() - text.as_ptr().addr();
            let index = starts.partition_point(|&start| start <= offset) - 1;
            let (number, line) = paragraph[index];
            let start = offset - starts[index];
            tags.push((number, &line[start..start + tag.len()]));
        }
    }
    tags
}
