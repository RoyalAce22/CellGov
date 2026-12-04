//! The `pending` marker: a cell that states why it cannot be measured
//! yet.

use std::path::Path;

use super::super::model::TitleManifest;
use super::{reference_key, REFERENCE_FIRMWARE};

/// The floor the fixture states: metadata, far below the reference.
const FLOOR: &str = "1.50";

fn manifest_with(rows: &str) -> String {
    format!(
        r#"
[title]
content_id = "NPAA00200"
short_name = "pending-fixture"
display_name = "Pending cell fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "psn-hdd"
system_ver = "{FLOOR}"

[checkpoint]
kind = "first-rsx-write"
{rows}
"#
    )
}

/// A row that repeats the reference cell with `pending = "<reason>"`.
fn pending_row(reason: &str) -> String {
    format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\npending = \"{reason}\"\n"
    )
}

fn origin() -> &'static Path {
    Path::new("title_manifests/pending-fixture.toml")
}

const REASON: &str = "the firmware is not obtainable";

#[test]
fn a_row_carries_the_reason_the_reference_cell_cannot_be_measured() {
    let text = manifest_with(&pending_row(REASON));
    let m = TitleManifest::load_from_text(&text, origin()).expect("manifest loads");
    assert_eq!(m.matrix.len(), 1);
    let cell = m.cell(&reference_key(false)).expect("the reference cell");
    assert_eq!(cell.pending.as_deref(), Some(REASON));
}

#[test]
fn a_cell_that_states_no_reason_is_not_pending() {
    let m = TitleManifest::load_from_text(&manifest_with(""), origin()).expect("manifest loads");
    assert_eq!(m.matrix[0].pending, None);
}

#[test]
fn a_row_beside_the_reference_cell_carries_its_own_reason() {
    let text = manifest_with(&format!(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\npending = \"{REASON}\"\n"
    ));
    let m = TitleManifest::load_from_text(&text, origin()).expect("manifest loads");
    assert_eq!(m.matrix[0].pending, None);
    assert_eq!(m.matrix[1].pending.as_deref(), Some(REASON));
}

/// The words a refusal of a reason that breaks its table cell names.
const TABLE_BREAK: &[&str] = &["pending", "markdown table"];

/// A reason refusal row: the case, the `[[bench.matrix]]` rows it
/// appends to the fixture, and the words the refusal names.
type ReasonRefusal = (&'static str, fn() -> String, &'static [&'static str]);

const REASON_REFUSALS: &[ReasonRefusal] = &[
    (
        // An empty reason names nothing.
        "a reason of whitespace only",
        || pending_row("   "),
        &["pending", "empty"],
    ),
    (
        // A pipe ends the table cell the reason renders in.
        "a reason carrying a table separator",
        || pending_row("the loader fails | the boot ends early"),
        TABLE_BREAK,
    ),
    (
        // A newline ends the table row the reason renders in.
        "a reason carrying a newline in a multi-line string",
        || {
            format!(
                "
[[bench.matrix]]
fw = \"{FLOOR}\"
game_ver = \"base\"
pending = \"\"\"
the loader fails
the boot ends early\"\"\"
"
            )
        },
        TABLE_BREAK,
    ),
    (
        // A bare carriage return ends the table row the reason renders
        // in.
        "a reason carrying a bare carriage return",
        || pending_row("the loader fails\\rthe boot ends early"),
        TABLE_BREAK,
    ),
];

#[test]
fn a_reason_that_cannot_render_in_a_table_cell_is_refused_naming_its_fault() {
    assert_eq!(REASON_REFUSALS.len(), 4, "a reason row was added or lost");
    for (case, rows, needles) in REASON_REFUSALS {
        let text = manifest_with(&rows());
        let err = match TitleManifest::load_from_text(&text, origin()) {
            Ok(m) => panic!("{case}: loaded, want a refusal naming {needles:?}\n{text}\n-> {m:?}"),
            Err(err) => err.to_string(),
        };
        for needle in *needles {
            assert!(
                err.contains(needle),
                "{case}: refusal does not name {needle:?}: {err}\n{text}"
            );
        }
    }
}
