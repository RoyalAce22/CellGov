//! Convention guard: each `Facts:` line names facts that exist.
//!
//! The doc comment of an item whose reads are in the facts archive ends
//! with a `Facts:` line. The row form names tags of `tag.tsv` and ids of
//! `fact.tsv`, each in a code span. The older page form names a fact
//! page, and stays valid only while that page exists. The guard reads
//! each `Facts:` line in shipped Rust, under `docs/` and in the
//! microtest READMEs, with the lines that continue it.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use cellgov_facts_archive::{
    facts_line, read_tables, FactsLine, TableTexts, FACT, FACTS_PREFIX, FACT_CITATION, FACT_TAG,
    TAG,
};
use common::{public_text_files, read, workspace_root};

/// The comment markers that a `Facts:` line may sit behind, longest first.
const COMMENT_MARKERS: &[&str] = &["//!", "///", "//"];

/// Floor on the `Facts:` lines found. The tree holds several hundred; a
/// count below this means the reader stopped finding them.
const MIN_FACTS_LINES: usize = 300;

/// The comment marker of `line` and its text past the marker, trimmed.
/// A line with no marker gives an empty marker and the trimmed line.
fn comment_text(line: &str) -> (&'static str, &str) {
    let trimmed = line.trim();
    COMMENT_MARKERS
        .iter()
        .find_map(|marker| Some((*marker, trimmed.strip_prefix(marker)?.trim())))
        .unwrap_or(("", trimmed))
}

/// Each `Facts:` line of `source`: its 1-based line, and its text with
/// each continuation line joined by one space.
///
/// A continuation line carries the same comment marker and some text,
/// and follows a line that does not end in a period.
fn facts_lines(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let (marker, text) = comment_text(lines[index]);
        if !text.starts_with(FACTS_PREFIX) {
            index += 1;
            continue;
        }
        let first = index + 1;
        let mut joined = text.to_string();
        while !joined.ends_with('.') {
            let Some(next) = lines.get(index + 1) else {
                break;
            };
            let (next_marker, next_text) = comment_text(next);
            if next_marker != marker || next_text.is_empty() {
                break;
            }
            joined.push(' ');
            joined.push_str(next_text);
            index += 1;
        }
        found.push((first, joined));
        index += 1;
    }
    found
}

/// Each tag of `tag.tsv` and each id of `fact.tsv`.
fn known_names(root: &Path) -> BTreeSet<String> {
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
    let ids = tables.facts.iter().map(|row| row.id.clone());
    tags.chain(ids).collect()
}

#[test]
fn a_facts_line_is_read_with_the_lines_that_continue_it() {
    let source = "\
//! Facts: `docs/reference/facts/lv1/network.md`, sections
//! `net_control` and `The state word`.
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
";
    let expected: Vec<(usize, String)> = [
        (
            1,
            "Facts: `docs/reference/facts/lv1/network.md`, sections `net_control` and `The state word`.",
        ),
        (5, "Facts: `hcall:net_control`, `unit:ppu`."),
        (7, "Facts: `topic:time_base`."),
        (8, "Facts: `hcall:net_control`"),
        (10, "Facts: `hcall:net_control`"),
        (12, "Facts: `unit:ppu`."),
        (13, "Facts: `unit:spu`."),
        (14, "Facts: `unit:ppu`, and Facts: in prose"),
    ]
    .into_iter()
    .map(|(line, text)| (line, text.to_string()))
    .collect();
    assert_eq!(facts_lines(source), expected);
}

#[test]
fn every_facts_line_names_a_known_fact_or_an_existing_page() {
    let root = workspace_root();
    let known = known_names(root);
    assert!(
        !known.is_empty(),
        "the facts tables name no tag and no fact"
    );
    let mut seen = 0usize;
    let mut faults = Vec::new();
    for file in public_text_files(root) {
        let shown = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        for (line, text) in facts_lines(&read(&file)) {
            seen += 1;
            let at = format!("  {shown}:{line}");
            match facts_line(&text) {
                Ok(FactsLine::Rows(names)) => faults.extend(
                    names
                        .into_iter()
                        .filter(|name| !known.contains(name))
                        .map(|name| format!("{at}  `{name}` is in neither tag.tsv nor fact.tsv")),
                ),
                Ok(FactsLine::Pages(pages)) => faults.extend(
                    pages
                        .into_iter()
                        .filter(|page| !root.join(page).is_file())
                        .map(|page| format!("{at}  the page {page} does not exist")),
                ),
                Err(error) => faults.push(format!("{at}  {error}")),
            }
        }
    }
    assert!(
        seen >= MIN_FACTS_LINES,
        "gate went vacuous: only {seen} `Facts:` line(s) found, expected at least {MIN_FACTS_LINES}"
    );
    assert!(
        faults.is_empty(),
        "{} `Facts:` line(s) do not have the form ``Facts: `<tag or fact id>`, ...`` with \
         names of docs/reference/facts/tables/, or name a fact page that does not exist:\n{}",
        faults.len(),
        faults.join("\n")
    );
}
