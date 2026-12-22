//! Checks facts references in public text against the facts archive.

mod common;
#[path = "facts_line_guard/prose.rs"]
mod prose;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cellgov_facts_archive::{
    facts_line, read_tables, tag_mentions, Status, TableTexts, FACT, FACTS_PREFIX, FACT_CITATION,
    FACT_TAG, TAG, TAG_KINDS,
};
use common::{files_under, public_text_files, read, workspace_root};
use prose::{markdown_regions, markdown_tags, rust_regions, MarkdownKind};

/// A count below this minimum means the guard missed part of its expected input.
const MIN_FACTS_LINES: usize = 300;

fn fact_text_files(root: &Path) -> Vec<PathBuf> {
    let mut files = public_text_files(root);
    let readme = |path: &Path| path.file_name().is_some_and(|name| name == "README.md");
    for group in ["crates", "apps", "bridges"] {
        files_under(&root.join(group), &readme, &mut files);
    }
    files
}

fn may_contain_tag(source: &str) -> bool {
    // A quote or comment marker can separate the opening backtick from the tag.
    source.contains('`')
        && source
            .match_indices(':')
            .any(|(at, _)| TAG_KINDS.iter().any(|kind| source[..at].ends_with(kind)))
}

#[derive(Debug, PartialEq, Eq)]
enum Reference<'a> {
    FactsLine(String),
    ProseTag(&'a str),
}

fn starts_list_continuation(text: &str) -> bool {
    let Some((name, tail)) = text.strip_prefix('`').and_then(|rest| rest.split_once('`')) else {
        return false;
    };
    !name.is_empty() && (matches!(tail, "" | "," | ".") || tail.starts_with(", `"))
}

fn explicit_lists<'a>(
    lines: &[(usize, &str)],
    found: &mut Vec<(usize, Reference<'a>)>,
) -> BTreeSet<usize> {
    let mut list_lines = BTreeSet::new();
    let mut index = 0;
    while index < lines.len() {
        let (first, text) = lines[index];
        let text = text.trim();
        if !text.starts_with(FACTS_PREFIX) {
            index += 1;
            continue;
        }
        let mut joined = text.to_string();
        while let Some(&(_, next_text)) = lines.get(index + 1) {
            let next_text = next_text.trim();
            if next_text.is_empty()
                || next_text.starts_with(FACTS_PREFIX)
                || (joined.ends_with('.') && !starts_list_continuation(next_text))
            {
                break;
            }
            joined.push(' ');
            joined.push_str(next_text);
            index += 1;
        }
        list_lines.extend(first..=lines[index].0);
        found.push((first, Reference::FactsLine(joined)));
        index += 1;
    }
    list_lines
}

fn numbered<'a>(first: usize, lines: &[&'a str]) -> Vec<(usize, &'a str)> {
    lines
        .iter()
        .copied()
        .enumerate()
        .map(|(i, text)| (first + i, text))
        .collect()
}

fn markdown_references<'a>(
    first: usize,
    lines: impl IntoIterator<Item = &'a str>,
    rustdoc: bool,
    found: &mut Vec<(usize, Reference<'a>)>,
) {
    markdown_regions(first, lines, rustdoc, |kind, lines| match kind {
        MarkdownKind::Prose => {
            let list_lines = explicit_lists(lines, found);
            found.extend(
                markdown_tags(lines, &list_lines)
                    .into_iter()
                    .map(|(line, tag)| (line, Reference::ProseTag(tag))),
            );
        }
        MarkdownKind::PlainExample => {
            explicit_lists(lines, found);
        }
        MarkdownKind::UnlabelledExample
            if lines
                .iter()
                .map(|(_, text)| text.trim())
                .find(|text| !text.is_empty())
                .is_some_and(|text| text.starts_with(FACTS_PREFIX)) =>
        {
            explicit_lists(lines, found);
        }
        MarkdownKind::RustExample | MarkdownKind::UnlabelledExample => {
            let first = lines[0].0;
            let example = lines
                .iter()
                .map(|&(_, text)| text)
                .collect::<Vec<_>>()
                .join("\n");
            if example.contains(FACTS_PREFIX) {
                // Snippets with unmatched tokens need not tokenize as complete Rust.
                let _ = rust_regions(&example, |line, _, lines| {
                    explicit_lists(&numbered(first + line - 1, lines), found);
                });
            }
        }
    });
}

/// Reports references with their 1-based starting line numbers.
fn references(source: &str, rust: bool) -> Vec<(usize, Reference<'_>)> {
    let mut found = Vec::new();
    if !source.contains(FACTS_PREFIX) && !may_contain_tag(source) {
        return found;
    }
    if rust {
        rust_regions(source, |first, doc, lines| {
            if doc {
                markdown_references(first, lines.iter().copied(), true, &mut found);
            } else {
                let lines = numbered(first, lines);
                let list_lines = explicit_lists(&lines, &mut found);
                for (line, text) in lines {
                    if !list_lines.contains(&line) {
                        found
                            .extend(tag_mentions(text).map(|tag| (line, Reference::ProseTag(tag))));
                    }
                }
            }
        })
        .expect("Rust source tokenizes");
    } else {
        markdown_references(1, source.lines(), false, &mut found);
    }
    found.sort_by_key(|(line, _)| *line);
    found
}

struct Names {
    live: BTreeSet<String>,
    withdrawn: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Eq)]
enum NameError<'a> {
    Unknown,
    Withdrawn { replacement: &'a str },
}

impl Names {
    fn check(&self, name: &str) -> Result<(), NameError<'_>> {
        if let Some(replacement) = self.withdrawn.get(name) {
            return Err(NameError::Withdrawn { replacement });
        }
        if self.live.contains(name) {
            Ok(())
        } else {
            Err(NameError::Unknown)
        }
    }
}

fn known_names(root: &Path) -> Names {
    let facts = root.join("docs/reference/facts");
    let firmware = read(&root.join("docs/reference/lv2/tables/firmware.tsv"));
    let tag = read(&facts.join(TAG.file()));
    let fact = read(&facts.join(FACT.file()));
    let fact_citation = read(&facts.join(FACT_CITATION.file()));
    let fact_tag = read(&facts.join(FACT_TAG.file()));
    let tables = read_tables(&TableTexts {
        firmware: &firmware,
        tag: &tag,
        fact: &fact,
        fact_citation: &fact_citation,
        fact_tag: &fact_tag,
    })
    .unwrap_or_else(|e| panic!("the facts tables do not read: {e}"));
    let tags = tables.tags.iter().map(|row| row.tag.to_string());
    let ids = tables
        .facts
        .iter()
        .filter(|row| row.status != Status::Withdrawn)
        .map(|row| row.id.clone());
    let withdrawn = tables
        .facts
        .iter()
        .filter_map(|row| Some((row.id.clone(), row.replaced_by.clone()?)))
        .collect();
    Names {
        live: tags.chain(ids).collect(),
        withdrawn,
    }
}

#[test]
fn a_facts_line_is_read_with_the_lines_that_continue_it() {
    type Case<'a> = (&'a str, bool, &'a str, &'a [(usize, Reference<'a>)]);

    let facts = |line, text: &str| (line, Reference::FactsLine(text.to_string()));
    let missing = |line| (line, Reference::ProseTag("topic:missing_section"));
    let rust_lists = "\
//! Facts: `hcall:net_control`,
//! `topic:lv1.network.state_word`.
//! The next sentence.

/// Facts: `hcall:net_control`,
/// `unit:ppu`.
// Facts: `topic:time_base`.
/// Facts: `hcall:net_control`
// `unit:ppu`.
/// Facts: `hcall:net_control`
///
/// Facts: `unit:ppu`.
    /// Facts: `unit:spu`.
//! Facts: `unit:ppu`, and Facts: in prose
let note = \"Facts: `unit:ppu`.\";
/// Facts: `unit:ppu`.
/// `unit:spu`.
/// Facts: `unit:ppu`.
/// `unit:spu` identifies the SPU.
/// Facts: `unit:ppu`.
/// ```text
/// A code example follows the list.
/// ```
";
    let rust_lists_expected = [
        facts(
            1,
            "Facts: `hcall:net_control`, `topic:lv1.network.state_word`.",
        ),
        facts(5, "Facts: `hcall:net_control`, `unit:ppu`."),
        facts(7, "Facts: `topic:time_base`."),
        facts(8, "Facts: `hcall:net_control`"),
        (9, Reference::ProseTag("unit:ppu")),
        facts(10, "Facts: `hcall:net_control`"),
        facts(12, "Facts: `unit:ppu`."),
        facts(13, "Facts: `unit:spu`."),
        facts(14, "Facts: `unit:ppu`, and Facts: in prose"),
        facts(16, "Facts: `unit:ppu`. `unit:spu`."),
        facts(18, "Facts: `unit:ppu`."),
        (19, Reference::ProseTag("unit:spu")),
        facts(20, "Facts: `unit:ppu`."),
    ];
    let rust_comments = r#"
fn example() {
    let literal = r"
    // `topic:inside_literal`
    ";
    let text = "é"; // See `topic:trailing_comment`.
    /* See `topic:block_comment`. */
}
/** See `topic:block_doc_comment`. */
fn documented() {}
"#;
    let fenced_markdown = "\
`topic:before_fence`
> ~~~rust
> let literal = \"`topic:inside_example`\";
> ~~~
````rust
let other = \"`topic:inside_other_example`\";
```
let still_inside = \"`topic:still_inside_example`\";
````
`topic:after_fence`";
    let cases: &[Case<'_>] = &[
        (
            "Markdown fence lines that do not close a fence",
            false,
            "```text\n~~~\n`topic:inside_example`\n```rust\n`topic:inside_example`\n```\n`topic:missing_section`",
            &[missing(7)],
        ),
        (
            "Markdown fenced explicit list and raw string",
            false,
            "```rust\nlet literal = r\"\n// Facts: `topic:missing_section`.\n\";\n// Facts: `unit:ppu`.\n```",
            &[facts(5, "Facts: `unit:ppu`.")],
        ),
        (
            "Markdown fenced fact list",
            false,
            "```rust\n//! Facts: `hcall:net_control`,\n//! `unit:ppu`.\n```",
            &[facts(2, "Facts: `hcall:net_control`, `unit:ppu`.")],
        ),
        (
            "Markdown fenced malformed list stops at the closing fence",
            false,
            "> ```rust\n> // Facts: `unit:ppu`\n> ```\n> `topic:missing_section`",
            &[facts(2, "Facts: `unit:ppu`"), missing(4)],
        ),
        (
            "Markdown fenced tags",
            false,
            fenced_markdown,
            &[
                (1, Reference::ProseTag("topic:before_fence")),
                (10, Reference::ProseTag("topic:after_fence")),
            ],
        ),
        (
            "Markdown indented code with container markers",
            false,
            "    > Facts: `topic:missing_section`.\n    - Facts: `topic:missing_section`.\n\nFacts: `unit:ppu`.",
            &[facts(4, "Facts: `unit:ppu`.")],
        ),
        (
            "Markdown inline triple delimiters",
            false,
            "```literal```\nSee `topic:missing_section`.",
            &[missing(2)],
        ),
        (
            "Markdown list fence with a blank line",
            false,
            "- ```text\n  a\n\n  `topic:inside_example`\n  ```\n\nSee `topic:missing_section`.",
            &[missing(7)],
        ),
        (
            "Markdown multiline code span",
            false,
            "See `\ntopic:missing_section\n`.",
            &[missing(2)],
        ),
        (
            "Markdown multiline literal backticks",
            false,
            "See ``the literal\n`topic:example` here`` and `topic:missing_section`.",
            &[missing(2)],
        ),
        (
            "Markdown ordered list fence",
            false,
            "1. ~~~\n   `topic:example`\n\nSee `topic:missing_section`.",
            &[missing(4)],
        ),
        (
            "Markdown prose tag",
            false,
            "See the facts of `topic:missing_section`.",
            &[missing(1)],
        ),
        (
            "Markdown quoted lists stay in their container",
            false,
            "> Facts: `unit:ppu`,\n> `unit:spu`.\n> Facts: `unit:spu`\n# Outside `topic:missing_section`\nFacts: `unit:ppu`.",
            &[
                facts(1, "Facts: `unit:ppu`, `unit:spu`."),
                facts(3, "Facts: `unit:spu`"),
                missing(4),
                facts(5, "Facts: `unit:ppu`."),
            ],
        ),
        (
            "Markdown quoted multiline code span",
            false,
            "> See `\n> topic:missing_section\n> `.",
            &[missing(2)],
        ),
        (
            "Markdown text example with an explicit facts list",
            false,
            "```text\nFacts: `lv1.network.unknown_fact`.\n\n`topic:inside_example`\n```\n`topic:missing_section`",
            &[facts(2, "Facts: `lv1.network.unknown_fact`."), missing(6)],
        ),
        (
            "Markdown unlabelled Rust example with a commented facts list",
            false,
            "```\nlet x = 1;\n// Facts: `unit:ppu`.\n```",
            &[facts(3, "Facts: `unit:ppu`.")],
        ),
        (
            "Markdown unlabelled example with an explicit facts list",
            false,
            "```\n\nFacts: `lv1.network.unknown_fact`.\n```",
            &[facts(3, "Facts: `lv1.network.unknown_fact`.")],
        ),
        (
            "Markdown unordered list fence",
            false,
            "- ```rust\n  `topic:example`\n  ```\n\nSee `topic:missing_section`.",
            &[missing(5)],
        ),
        (
            "Rust block comment lists stop at the comment end",
            true,
            "/* Facts: `unit:ppu` */ let x = 1; /* `topic:missing_section` */\n/* Facts: `unit:spu`. */",
            &[facts(1, "Facts: `unit:ppu`"), missing(1), facts(2, "Facts: `unit:spu`.")],
        ),
        (
            "Rust block doc blank star line ends a list",
            true,
            "/**\n * Facts: `unit:ppu`\n *\n * `topic:missing_section`.\n */",
            &[facts(2, "Facts: `unit:ppu`"), missing(4)],
        ),
        (
            "Rust block doc fences and explicit example lists",
            true,
            "/**\n * ```no_run\n * let literal = \"`topic:inside_example`\";\n * // Facts: `unit:spu`.\n * ```\n * See `topic:missing_section`.\n */",
            &[facts(4, "Facts: `unit:spu`."), missing(6)],
        ),
        (
            "Rust block doc inner comment fence",
            true,
            "/*!\n * ```no_run\n * let literal = \"`topic:inside_example`\";\n * ```\n */",
            &[],
        ),
        (
            "Rust block doc list with an unknown fact ID",
            true,
            "/**\n * Facts: `unit:ppu`,\n * `lv1.network.unknown_fact`.\n */",
            &[facts(2, "Facts: `unit:ppu`, `lv1.network.unknown_fact`.")],
        ),
        (
            "Rust comments and raw literal",
            true,
            rust_comments,
            &[
                (6, Reference::ProseTag("topic:trailing_comment")),
                (7, Reference::ProseTag("topic:block_comment")),
                (9, Reference::ProseTag("topic:block_doc_comment")),
            ],
        ),
        (
            "Rust comments apart by a blank line",
            true,
            "// Facts: `unit:ppu`,\n\n// `unit:spu`.",
            &[
                facts(1, "Facts: `unit:ppu`,"),
                (3, Reference::ProseTag("unit:spu")),
            ],
        ),
        (
            "Rust doc comment",
            true,
            "/// See the facts of `topic:missing_section`.",
            &[missing(1)],
        ),
        (
            "Rust doc fence with a string literal and an explicit example list",
            true,
            "/// ```\n/// let literal = r\"\n/// // Facts: `topic:inside_literal`.\n/// \";\n/// // Facts: `unit:ppu`.\n/// ```\n/// See `topic:missing_section`.",
            &[facts(5, "Facts: `unit:ppu`."), missing(7)],
        ),
        (
            "Rust doc multiline code span",
            true,
            "/// See `\n/// topic:missing_section\n/// `.",
            &[missing(2)],
        ),
        ("Rust fact lists", true, rust_lists, &rust_lists_expected),
        (
            "Rust fact lists continue past a period",
            true,
            "// Facts: `unit:ppu`.\n// `unit:spu`, `unit:ppu`.\n// `unit:spu`,\n// `unit:ppu`.\n// `unit:spu`",
            &[facts(
                1,
                "Facts: `unit:ppu`. `unit:spu`, `unit:ppu`. `unit:spu`, `unit:ppu`. `unit:spu`",
            )],
        ),
        (
            "Rust fact lists stop at a blank comment and at the next list",
            true,
            "// Facts: `unit:ppu`\n// Facts: `unit:spu`\n//\n// `unit:ppu`.",
            &[
                facts(1, "Facts: `unit:ppu`"),
                facts(2, "Facts: `unit:spu`"),
                (4, Reference::ProseTag("unit:ppu")),
            ],
        ),
        (
            "Rust fact lists stop at intervening code",
            true,
            "let x = 1; // Facts: `unit:ppu`,\nlet y = 2; // `unit:spu`.",
            &[
                facts(1, "Facts: `unit:ppu`,"),
                (2, Reference::ProseTag("unit:spu")),
            ],
        ),
        (
            "Rust multiline string literals",
            true,
            "let raw = r\"\n// Facts: `topic:missing_section`.\n\";\nlet cooked = \"\n// Facts: `topic:missing_section`.\n\";",
            &[],
        ),
        (
            "Rust nested block comment",
            true,
            "/* outer /* inner */ `topic:missing_section` */\nfn f() {}",
            &[missing(1)],
        ),
        (
            "Rust string literal",
            true,
            "let tag = \"`topic:missing_section`\";",
            &[],
        ),
        (
            "Rust trailing comment after tick literal",
            true,
            "const TICK: char = '`'; // See `topic:missing_section`.",
            &[missing(1)],
        ),
        (
            "Rust trailing fact list with an unknown fact ID",
            true,
            "let x = 1; // Facts: `lv1.network.unknown_fact`.",
            &[facts(1, "Facts: `lv1.network.unknown_fact`.")],
        ),
        (
            "Rust whitespace and BOM before ordinary comments",
            true,
            "\u{feff}// Facts: `lv1.network.unknown_fact`.\n\u{200e}// Facts: `unit:ppu`,\n\u{200f}// `unit:spu`.\nfn main() {}",
            &[
                facts(1, "Facts: `lv1.network.unknown_fact`."),
                facts(2, "Facts: `unit:ppu`, `unit:spu`."),
            ],
        ),
    ];
    for &(name, rust, source, expected) in cases {
        assert_eq!(references(source, rust), expected, "{name}");
    }
}

#[cfg(test)]
mod name_tests {
    use super::{known_names, workspace_root, NameError};

    #[test]
    fn withdrawn_fact_ids_point_to_their_live_replacements() {
        let names = known_names(workspace_root());
        let cases = [
            (
                "lv1.network.net_control.return_register",
                Err(NameError::Withdrawn {
                    replacement: "lv1.network.net_control.return_status",
                }),
            ),
            ("lv1.network.net_control.return_status", Ok(())),
            (
                "lv1.network.net_set_interrupt_mask.return_register",
                Err(NameError::Withdrawn {
                    replacement: "lv1.network.net_set_interrupt_mask.return_status",
                }),
            ),
            ("lv1.network.net_set_interrupt_mask.return_status", Ok(())),
            ("topic:missing_section", Err(NameError::Unknown)),
        ];
        for (id, expected) in cases {
            assert_eq!(names.check(id), expected, "{id}");
        }
    }
}

#[test]
fn every_facts_reference_names_a_known_tag_or_live_fact() {
    let root = workspace_root();
    let known = known_names(root);
    assert!(
        !known.live.is_empty(),
        "the facts tables name no tag and no fact"
    );
    let mut seen = 0usize;
    let mut prose_seen = 0usize;
    let mut faults = Vec::new();
    let files = fact_text_files(root);
    for readme in [
        "bridges/rpcs3-patch/README.md",
        "bridges/runner_ps3/README.md",
        "crates/cellgov_fuzz/counterexamples/README.md",
    ] {
        assert!(
            files.contains(&root.join(readme)),
            "the facts scan missed {readme}"
        );
    }
    for file in files {
        let shown = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        let rust = file.extension().is_some_and(|extension| extension == "rs");
        for (line, reference) in references(&read(&file), rust) {
            let at = format!("  {shown}:{line}");
            let mut check = |name: &str| match known.check(name) {
                Ok(()) => {}
                Err(NameError::Unknown) => {
                    faults.push(format!("{at}  `{name}` is in neither tag.tsv nor fact.tsv"));
                }
                Err(NameError::Withdrawn { replacement }) => {
                    faults.push(format!(
                        "{at}  `{name}` was withdrawn. Use `{replacement}`."
                    ));
                }
            };
            match reference {
                Reference::FactsLine(text) => {
                    seen += 1;
                    match facts_line(&text) {
                        Ok(names) => names.iter().for_each(|name| check(name)),
                        Err(error) => faults.push(format!("{at}  {error}")),
                    }
                }
                Reference::ProseTag(tag) => {
                    prose_seen += 1;
                    check(tag);
                }
            }
        }
    }
    assert!(
        seen >= MIN_FACTS_LINES,
        "gate went vacuous: only {seen} `Facts:` line(s) found, expected at least {MIN_FACTS_LINES}"
    );
    assert!(prose_seen > 0, "gate went vacuous: no prose tag found");
    assert!(
        faults.is_empty(),
        "{} invalid facts reference(s):\n{}",
        faults.len(),
        faults.join("\n")
    );
}
