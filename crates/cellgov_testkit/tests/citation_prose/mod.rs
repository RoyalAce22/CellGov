//! The prose paragraphs of a source file, which the citation guard reads
//! for a firmware fact that wraps from one line to the next.

/// The comment marker that opens `line`: `//!`, `///` or `//`, or `""`
/// for a line that no Rust comment opens.
pub fn comment_marker(line: &str) -> &'static str {
    let s = line.trim_start();
    ["//!", "///", "//"]
        .into_iter()
        .find(|m| s.starts_with(m))
        .unwrap_or("")
}

/// The byte offset of the `//` that opens a trailing comment on a Rust
/// code line, or `None`.
///
/// A `//` opens no comment when it sits in one of these:
/// - a string literal, with its escapes;
/// - a raw string literal, `r"..."` or `r#"..."#`;
/// - a character literal such as `'"'`;
/// - a block comment, `/* ... */`.
///
/// A string or block comment that the line does not close continues on
/// the next line, so the line has no trailing comment.
pub fn trailing_comment(line: &str) -> Option<usize> {
    // Most code lines carry no `//`; they need no walk.
    if !line.contains("//") {
        return None;
    }
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => return Some(i),
            b'/' if bytes.get(i + 1) == Some(&b'*') => i += 2 + line[i + 2..].find("*/")? + 2,
            b'"' => i = string_end(bytes, i + 1)?,
            b'r' => match raw_string_hashes(bytes, i) {
                Some(hashes) => {
                    let body = i + 2 + hashes;
                    let close = format!("\"{}", "#".repeat(hashes));
                    i = body + line[body..].find(&close)? + close.len();
                }
                None => i += 1,
            },
            b'\'' => i = char_literal_end(line, i),
            _ => i += 1,
        }
    }
    None
}

/// The offset past the `"` that closes the string whose text starts at
/// `from`, or `None` when the line does not close it.
fn string_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// The count of `#` between the `r` at `at` and the `"` of a raw string
/// literal, or `None` when no raw string literal opens at `at`.
fn raw_string_hashes(bytes: &[u8], at: usize) -> Option<usize> {
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    // `br"` and `cr"` are raw literals too; any other letter before `r`
    // makes `r` part of an identifier.
    let starts_token = match at.checked_sub(1).map(|p| bytes[p]) {
        None => true,
        Some(b'b' | b'c') => at < 2 || !ident(bytes[at - 2]),
        Some(b) => !ident(b),
    };
    let hashes = bytes[at + 1..].iter().take_while(|&&b| b == b'#').count();
    (starts_token && bytes.get(at + 1 + hashes) == Some(&b'"')).then_some(hashes)
}

/// The offset past the character literal that opens at the `'` at `at`,
/// or `at + 1` when the `'` opens a lifetime or a label.
fn char_literal_end(line: &str, at: usize) -> usize {
    let rest = &line[at + 1..];
    if rest.starts_with('\\') {
        return rest
            .get(2..)
            .and_then(|r| r.find('\''))
            .map_or(at + 1, |close| at + 3 + close + 1);
    }
    match rest.chars().next() {
        Some(c) if rest[c.len_utf8()..].starts_with('\'') => at + 1 + c.len_utf8() + 1,
        _ => at + 1,
    }
}

/// The prose paragraphs of `source`.
///
/// A paragraph is a run of lines that share one comment marker and carry
/// text after it. A blank line or a bare marker ends the run. In Rust, a
/// line that no comment opens is not part of the paragraph above it:
/// - its trailing comment opens a paragraph, which the comment lines
///   below it continue;
/// - a line with no trailing comment is a paragraph of its own.
///
/// In Markdown, every line has the empty marker, so a paragraph runs to a
/// blank line.
pub fn prose_paragraphs(source: &str, markdown: bool) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut open: Option<&str> = None;
    for (n, line) in source.lines().enumerate() {
        let leading = if markdown { "" } else { comment_marker(line) };
        let code_line = !markdown && leading.is_empty();
        let trailing = if code_line {
            trailing_comment(line)
        } else {
            None
        };
        let (marker, text) = match trailing {
            Some(at) => {
                let comment = &line[at..];
                let marker = comment_marker(comment);
                (marker, comment[marker.len()..].trim())
            }
            None => (leading, line.trim_start()[leading.len()..].trim()),
        };
        if text.is_empty() {
            open = None;
            continue;
        }
        match paragraphs.last_mut() {
            Some(p) if open == Some(marker) && !code_line => {
                p.last = n + 1;
                p.text.push(' ');
                p.text.push_str(text);
            }
            _ => paragraphs.push(Paragraph {
                first: n + 1,
                last: n + 1,
                text: text.to_string(),
            }),
        }
        open = Some(marker);
    }
    paragraphs
}

/// One paragraph of [`prose_paragraphs`].
pub struct Paragraph {
    /// The 1-based first line.
    pub first: usize,
    /// The 1-based last line.
    pub last: usize,
    /// The text of the lines, without their comment markers, joined by
    /// single spaces.
    pub text: String,
}

/// The sentences of `paragraph`. A sentence ends at a word that ends
/// with a full stop.
pub fn sentences(paragraph: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for word in paragraph.split_whitespace() {
        current.push(word);
        if word.ends_with('.') {
            found.push(current.join(" "));
            current.clear();
        }
    }
    if !current.is_empty() {
        found.push(current.join(" "));
    }
    found
}
