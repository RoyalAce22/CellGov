//! `[[bench.matrix]]` parsing -- the reference cell, row defaults, and
//! the refusal shapes.

use std::path::Path;

use super::super::checkpoint::CheckpointTrigger;
use super::super::model::TitleManifest;
use super::{
    reference_key, CellExpectation, CellKey, ManifestError, BASE_GAME_VER, REFERENCE_FIRMWARE,
};

/// The floor every hdd fixture below states: metadata, below the
/// reference firmware.
const FLOOR: &str = "4.91";

/// A psn-hdd manifest at [`FLOOR`] whose `[[bench.matrix]]` rows are
/// `rows`.
fn hdd_with(rows: &str) -> String {
    hdd_at(Some(FLOOR), rows)
}

/// A psn-hdd manifest whose `[title] system_ver` is `system_ver` and
/// whose `[[bench.matrix]]` rows are `rows`.
fn hdd_at(system_ver: Option<&str>, rows: &str) -> String {
    let system_ver = system_ver.map_or(String::new(), |v| format!("system_ver = \"{v}\"\n"));
    format!(
        r#"
[title]
content_id = "NPAA00100"
short_name = "cell-fixture"
display_name = "Cell matrix fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "psn-hdd"
bench_max_steps = 100_000_000
{system_ver}
[checkpoint]
kind = "first-rsx-write"
{rows}
"#
    )
}

/// A firmware-exec manifest whose `[title]` ends in `title_tail` and
/// whose `[[bench.matrix]]` rows are `rows`.
fn firmware_exec_with(title_tail: &str, rows: &str) -> String {
    format!(
        r#"
[title]
content_id = "FWEXEC"
short_name = "fwexec-fixture"
display_name = "Firmware-exec cell fixture"
eboot_candidates = ["vsh.self"]
year = 2025
developer = "test-developer"
engine = "test-engine"
distribution = "firmware-exec"
{title_tail}
[source]
kind = "firmware-exec"
path = "dev_flash/vsh/module"

[checkpoint]
kind = "process-exit"
{rows}
"#
    )
}

fn origin() -> &'static Path {
    Path::new("title_manifests/cell-fixture.toml")
}

fn load(text: &str) -> TitleManifest {
    TitleManifest::load_from_text(text, origin()).expect("manifest loads")
}

fn refusal_err(text: &str) -> ManifestError {
    TitleManifest::load_from_text(text, origin()).expect_err("manifest is refused")
}

fn refusal(text: &str) -> String {
    refusal_err(text).to_string()
}

/// The reference cell of a title with a version axis.
fn reference() -> CellKey {
    reference_key(false)
}

// -- the reference cell --

#[test]
fn the_reference_firmware_is_a_system_software_version() {
    assert!(cellgov_install::system_ver::SystemVersion::parse(REFERENCE_FIRMWARE).is_some());
    assert_eq!(
        reference().label(),
        format!("fw {REFERENCE_FIRMWARE} x base")
    );
    assert_eq!(
        reference_key(true).label(),
        format!("fw {REFERENCE_FIRMWARE}")
    );
}

#[test]
fn the_reference_cell_is_the_reference_firmware_whatever_the_floor() {
    for floor in ["1.50", "2.76", FLOOR, REFERENCE_FIRMWARE] {
        let m = load(&hdd_at(Some(floor), ""));
        assert_eq!(m.matrix.len(), 1, "{floor}");
        assert_eq!(m.matrix[0].key, reference(), "{floor}");
        assert_eq!(m.reference_key(), Some(reference()), "{floor}");
        assert_eq!(
            m.system_ver.as_deref(),
            Some(floor),
            "the floor stays as metadata"
        );
    }
}

#[test]
fn a_system_ver_newer_than_the_reference_firmware_is_refused() {
    for newer in ["4.94", "5.00", "10.01"] {
        let err = refusal(&hdd_at(Some(newer), ""));
        assert!(err.contains(&format!("{newer:?}")), "{err}");
        assert!(err.contains("newer than the reference firmware"), "{err}");
    }
}

#[test]
fn a_system_ver_that_is_no_system_software_version_is_refused() {
    for bad in ["base", "4.9x", "4.", "4.12345"] {
        let err = refusal(&hdd_at(Some(bad), ""));
        assert!(err.contains("system_ver"), "{err}");
        assert!(err.contains(&format!("{bad:?}")), "{err}");
    }
    let err = refusal(&hdd_at(Some("base"), ""));
    assert!(err.contains("no system-software version"), "{err}");
}

#[test]
fn a_row_at_the_floor_is_a_drift_cell_beside_the_reference() {
    let m = load(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{FLOOR}\"\ngame_ver = \"base\"\n"
    )));
    assert_eq!(m.matrix.len(), 2);
    assert_eq!(m.matrix[0].key, reference());
    assert_eq!(m.matrix[1].key.fw, FLOOR);
}

#[test]
fn a_manifest_with_no_bench_table_declares_the_reference_cell_alone() {
    let m = load(&hdd_with(""));
    assert_eq!(m.matrix.len(), 1);
    let cell = &m.matrix[0];
    assert_eq!(cell.key, reference());
    assert_eq!(cell.key.game_ver.as_deref(), Some(BASE_GAME_VER));
    assert_eq!(cell.expect, CellExpectation::Frontier);
    assert_eq!(cell.bench_max_steps, None);
    assert_eq!(cell.checkpoint, None);
    assert_eq!(cell.pending, None);
    assert_eq!(m.reference_key(), Some(reference()));
}

#[test]
fn an_empty_matrix_declares_the_reference_cell_alone() {
    let m = load(&hdd_with("\n[bench]\nmatrix = []\n"));
    assert_eq!(m.matrix.len(), 1);
    assert_eq!(m.matrix[0].key, reference());
}

#[test]
fn a_bench_table_with_no_matrix_key_declares_the_reference_cell_alone() {
    assert_eq!(load(&hdd_with("\n[bench]\n")).matrix.len(), 1);
}

#[test]
fn a_title_with_a_param_sfo_and_no_system_ver_is_refused() {
    let err = refusal(&hdd_at(None, ""));
    assert!(err.contains("system_ver"), "{err}");
    assert!(err.contains("PS3_SYSTEM_VER"), "{err}");
    assert!(err.contains("required"), "{err}");
}

#[test]
fn a_system_ver_that_cannot_name_a_store_directory_is_refused() {
    for bad in ["", ".4.91", "4.91.", "4 91", "../escape", "01.5000/"] {
        let err = refusal(&hdd_at(Some(bad), ""));
        assert!(
            err.contains("system_ver") && err.contains(&format!("{bad:?}")),
            "{bad:?} refused without naming system_ver and quoting the key: {err}"
        );
    }
}

#[test]
fn a_system_ver_on_a_firmware_exec_title_is_refused() {
    let err =
        TitleManifest::load_from_text(&firmware_exec_with("system_ver = \"4.91\"\n", ""), origin())
            .expect_err("a firmware-shipped title has no PARAM.SFO to state a floor")
            .to_string();
    assert!(err.contains("system_ver"), "{err}");
    assert!(err.contains("\"4.91\""), "{err}");
    assert!(err.contains("shipped inside the firmware"), "{err}");
}

#[test]
fn a_system_ver_on_a_manifest_relative_title_is_refused() {
    let err = refusal(&manifest_relative_with("system_ver = \"4.91\"\n", ""));
    assert!(err.contains("system_ver"), "{err}");
    assert!(err.contains("beside its manifest"), "{err}");
}

// -- rows beside the reference cell --

#[test]
fn a_row_may_declare_the_probe_expectation() {
    let m = load(&hdd_with(
        r#"
[[bench.matrix]]
fw = "3.55"
game_ver = "base"
expect = "probe"
"#,
    ));
    assert_eq!(m.matrix.len(), 2);
    assert_eq!(m.matrix[0].expect, CellExpectation::Frontier);
    assert_eq!(m.matrix[1].expect, CellExpectation::Probe);
}

#[test]
fn an_unknown_expectation_is_refused_and_names_the_accepted_ones() {
    let err = refusal(&hdd_with(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\nexpect = \"maybe\"\n",
    ));
    assert!(err.contains("\"maybe\""), "{err}");
    assert!(err.contains("frontier") && err.contains("probe"), "{err}");
}

#[test]
fn rows_keep_their_declaration_order_behind_the_reference_cell() {
    let m = load(&hdd_with(
        r#"
[[bench.matrix]]
fw = "3.55"
game_ver = "base"

[[bench.matrix]]
fw = "2.76"
game_ver = "base"

[[bench.matrix]]
fw = "3.55"
game_ver = "02.51"
"#,
    ));
    let order: Vec<(&str, Option<&str>)> = m
        .matrix
        .iter()
        .map(|c| (c.key.fw.as_str(), c.key.game_ver.as_deref()))
        .collect();
    assert_eq!(
        order,
        [
            (REFERENCE_FIRMWARE, Some(BASE_GAME_VER)),
            ("3.55", Some(BASE_GAME_VER)),
            ("2.76", Some(BASE_GAME_VER)),
            ("3.55", Some("02.51")),
        ]
    );
}

#[test]
fn an_explicitly_written_frontier_expectation_is_accepted_on_a_row() {
    let m = load(&hdd_with(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\nexpect = \"frontier\"\n",
    ));
    assert_eq!(m.matrix[1].expect, CellExpectation::Frontier);
}

mod row_refusal_tests {
    use super::*;

    /// The manifest that a row refusal appends its rows to.
    #[derive(Debug, Clone, Copy)]
    enum Fixture {
        /// [`hdd_with`]: a psn-hdd title with a game-version axis.
        Hdd,
        /// [`firmware_exec_with`] with nothing added to `[title]`: a
        /// firmware-shipped title, one cell per firmware.
        FirmwareExec,
    }

    impl Fixture {
        fn render(self, rows: &str) -> String {
            match self {
                Fixture::Hdd => hdd_with(rows),
                Fixture::FirmwareExec => firmware_exec_with("", rows),
            }
        }
    }

    /// The refusal a row expects.
    #[derive(Debug)]
    enum Want {
        /// A refusal whose message names every one of these.
        Names(&'static [&'static str]),
        /// [`ManifestError::Parse`], whatever the message.
        Parse,
    }

    /// A row refusal: the case, the fixture, the `[[bench.matrix]]`
    /// rows appended to it, and the refusal they draw.
    type RowRefusal = (&'static str, Fixture, &'static str, Want);

    const ROW_REFUSALS: &[RowRefusal] = &[
        (
            "an unknown key in a row",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\nbudget = 512\n",
            Want::Names(&["unknown field", "budget"]),
        ),
        (
            "the retired reference flag",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\nreference = true\n",
            Want::Names(&["unknown field", "reference"]),
        ),
        (
            "a repeated row",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n\
             \n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw 3.55 x base", "twice"]),
        ),
        (
            "a row with no game_ver on a title with a version axis",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\n",
            Want::Names(&["states no game_ver", "3.55"]),
        ),
        (
            "an empty fw",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw:", "\"\""]),
        ),
        (
            "a fw with a leading dot",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \".4.91\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw:", "\".4.91\""]),
        ),
        (
            "a fw with a trailing dot",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"4.91.\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw:", "\"4.91.\""]),
        ),
        (
            "a fw with a space",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"4 91\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw:", "\"4 91\""]),
        ),
        (
            "a fw that escapes its directory",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"../escape\"\ngame_ver = \"base\"\n",
            Want::Names(&["fw:", "\"../escape\""]),
        ),
        (
            "an empty game_ver",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"\"\n",
            Want::Names(&["game_ver", "\"\""]),
        ),
        (
            "a game_ver with a leading dot",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \".02.51\"\n",
            Want::Names(&["game_ver", "\".02.51\""]),
        ),
        (
            "a game_ver with a trailing dot",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"02.51.\"\n",
            Want::Names(&["game_ver", "\"02.51.\""]),
        ),
        (
            "a game_ver with a space",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"02 51\"\n",
            Want::Names(&["game_ver", "\"02 51\""]),
        ),
        (
            "a game_ver that escapes its directory",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"../escape\"\n",
            Want::Names(&["game_ver", "\"../escape\""]),
        ),
        (
            "a row that states no fw",
            Fixture::Hdd,
            "\n[[bench.matrix]]\ngame_ver = \"base\"\n",
            Want::Names(&["missing field `fw`"]),
        ),
        (
            "a negative per-cell cap",
            Fixture::Hdd,
            "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\nbench_max_steps = -1\n",
            Want::Parse,
        ),
        (
            // A firmware-shipped title has no game-version axis.
            "a game_ver on a firmware-exec title",
            Fixture::FirmwareExec,
            "\n[[bench.matrix]]\nfw = \"4.91\"\ngame_ver = \"base\"\n",
            Want::Names(&["does not apply", "game_ver", "\"base\""]),
        ),
        (
            // One firmware is one cell.
            "two firmware-exec rows naming one firmware",
            Fixture::FirmwareExec,
            "\n[[bench.matrix]]\nfw = \"4.91\"\n\n[[bench.matrix]]\nfw = \"4.91\"\n",
            Want::Names(&["twice", "fw 4.91"]),
        ),
    ];

    #[test]
    fn a_malformed_matrix_row_is_refused_naming_its_fault() {
        for fixture in [Fixture::Hdd, Fixture::FirmwareExec] {
            TitleManifest::load_from_text(&fixture.render(""), origin()).unwrap_or_else(|e| {
                panic!(
                    "{fixture:?} with no rows must load, so each row is refused by its rows: {e}"
                )
            });
        }
        assert_eq!(ROW_REFUSALS.len(), 18, "a row refusal was added or lost");
        for (case, fixture, rows, want) in ROW_REFUSALS {
            let text = fixture.render(rows);
            let err = match TitleManifest::load_from_text(&text, origin()) {
                Ok(m) => panic!("{case}: loaded, want {want:?}\n{text}\n-> {m:?}"),
                Err(err) => err,
            };
            match want {
                Want::Names(needles) => {
                    let message = err.to_string();
                    for needle in *needles {
                        assert!(
                            message.contains(needle),
                            "{case}: refusal does not name {needle:?}: {message}\n{rows}"
                        );
                    }
                }
                Want::Parse => assert!(
                    matches!(&err, ManifestError::Parse { .. }),
                    "{case}: want a parse refusal, got {err:?}\n{rows}"
                ),
            }
        }
    }
}

#[test]
fn every_refusal_names_the_manifest_it_came_from() {
    let err = refusal(&hdd_with("\n[[bench.matrix]]\nfw = \"3.55\"\n"));
    assert!(err.contains("cell-fixture.toml"), "{err}");
}

// -- a row repeating the reference cell --

#[test]
fn a_bare_row_repeating_the_reference_is_refused_as_adding_nothing() {
    for tail in ["", "expect = \"frontier\"\n"] {
        let err = refusal(&hdd_with(&format!(
            "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\n{tail}"
        )));
        assert!(err.contains("fw 4.93 x base"), "{err}");
        assert!(err.contains("reference cell"), "{err}");
        assert!(err.contains("adds nothing"), "{err}");
    }
}

#[test]
fn a_row_repeating_the_reference_cell_attaches_its_override_to_it() {
    let m = load(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\n\
         bench_max_steps = 250_000_000\n\
         checkpoint = {{ kind = \"pc\", pc = \"0x10381ce8\" }}\n"
    )));
    assert_eq!(
        m.matrix.len(),
        1,
        "the row attaches; it declares no second cell"
    );
    let cell = m.cell(&reference()).expect("the reference cell");
    assert_eq!(cell.bench_max_steps, Some(250_000_000));
    assert_eq!(cell.checkpoint, Some(CheckpointTrigger::Pc(0x1038_1ce8)));
    assert_eq!(cell.expect, CellExpectation::Frontier);
}

#[test]
fn a_row_repeating_the_reference_cell_attaches_its_pending_reason() {
    let m = load(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\n\
         pending = \"the boot faults before the checkpoint\"\n"
    )));
    assert_eq!(m.matrix.len(), 1);
    assert_eq!(
        m.matrix[0].pending.as_deref(),
        Some("the boot faults before the checkpoint")
    );
}

#[test]
fn a_row_repeating_the_reference_cell_as_a_probe_is_refused() {
    let err = refusal(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\nexpect = \"probe\"\n\
         bench_max_steps = 250_000_000\n"
    )));
    assert!(err.contains("fw 4.93 x base"), "{err}");
    assert!(err.contains("probe"), "{err}");
    assert!(err.contains("another cell"), "{err}");
}

#[test]
fn two_rows_repeating_the_reference_cell_are_refused_as_a_repeat() {
    let err = refusal(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\nbench_max_steps = 1\n\
         \n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\nbench_max_steps = 2\n"
    )));
    assert!(err.contains("fw 4.93 x base"), "{err}");
    assert!(err.contains("twice"), "{err}");
}

#[test]
fn a_row_at_the_reference_firmware_under_another_game_version_is_its_own_cell() {
    let m = load(&hdd_with(&format!(
        "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"02.51\"\n"
    )));
    assert_eq!(m.matrix.len(), 2);
    assert_eq!(m.matrix[1].key.game_ver.as_deref(), Some("02.51"));
}

// -- per-cell overrides --

#[test]
fn a_row_overrides_the_title_level_cap_for_itself_alone() {
    let m = load(&hdd_with(
        r#"
[[bench.matrix]]
fw = "3.55"
game_ver = "base"
bench_max_steps = 250_000_000
"#,
    ));
    assert_eq!(m.bench_max_steps, Some(100_000_000));
    assert_eq!(m.matrix[0].bench_max_steps, None);
    assert_eq!(m.matrix[1].bench_max_steps, Some(250_000_000));
}

#[test]
fn a_row_overrides_the_title_level_checkpoint_for_itself_alone() {
    let m = load(&hdd_with(
        r#"
[[bench.matrix]]
fw = "3.55"
game_ver = "base"
checkpoint = { kind = "pc", pc = "0x10381ce8" }
"#,
    ));
    assert_eq!(m.checkpoint, CheckpointTrigger::FirstRsxWrite);
    assert_eq!(m.matrix[0].checkpoint, None);
    assert_eq!(
        m.matrix[1].checkpoint,
        Some(CheckpointTrigger::Pc(0x1038_1ce8))
    );
}

#[test]
fn a_per_cell_checkpoint_is_refused_on_the_same_terms_as_the_title_level_one() {
    let unknown = refusal_err(&hdd_with(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n\
         checkpoint = { kind = \"halt\" }\n",
    ));
    match &unknown {
        ManifestError::UnknownCheckpointKind { kind, .. } => assert_eq!(kind, "halt"),
        other => panic!("expected UnknownCheckpointKind, got {other:?}"),
    }
    let no_pc = refusal_err(&hdd_with(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n\
         checkpoint = { kind = \"pc\" }\n",
    ));
    assert!(
        matches!(&no_pc, ManifestError::BadCheckpointPc { .. }),
        "{no_pc:?}"
    );
    assert!(no_pc.to_string().contains("requires a 'pc"), "{no_pc}");
    // The title-level parser reads the literal, so an unprefixed hex
    // string is refused here for the same reason.
    let bad_literal = refusal_err(&hdd_with(
        "\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n\
         checkpoint = { kind = \"pc\", pc = \"1ce8\" }\n",
    ));
    assert!(
        matches!(&bad_literal, ManifestError::BadCheckpointPc { .. }),
        "{bad_literal:?}"
    );
    assert!(
        bad_literal.to_string().contains("not a decimal u64"),
        "{bad_literal}"
    );
}

// -- a title shipped inside the firmware --

#[test]
fn a_firmware_exec_matrix_is_one_row_per_firmware_and_adds_no_cell() {
    let m = TitleManifest::load_from_text(
        &firmware_exec_with(
            "",
            r#"
[[bench.matrix]]
fw = "4.91"

[[bench.matrix]]
fw = "3.55"
expect = "probe"
"#,
        ),
        origin(),
    )
    .expect("manifest loads");
    assert_eq!(m.matrix.len(), 2);
    assert!(m.matrix.iter().all(|c| c.key.game_ver.is_none()));
    assert_eq!(m.matrix[0].key.fw, "4.91");
    assert_eq!(m.matrix[1].expect, CellExpectation::Probe);
    assert_eq!(m.system_ver, None);
    assert_eq!(
        m.reference_key(),
        Some(reference_key(true)),
        "its reference is a row it declares, or none"
    );
}

#[test]
fn a_firmware_exec_title_with_no_rows_declares_no_cells() {
    let m = TitleManifest::load_from_text(&firmware_exec_with("", ""), origin())
        .expect("manifest loads");
    assert!(m.matrix.is_empty());
}

// -- the nested layout --

/// The microtest layout, with every CellGov table under `[cellgov]`.
fn nested_cellgov_with(rows: &str) -> String {
    format!(
        r#"
[cellgov.title]
content_id = "NPAA00100"
short_name = "cell-fixture"
display_name = "Cell matrix fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "psn-hdd"
system_ver = "{FLOOR}"

[cellgov.checkpoint]
kind = "first-rsx-write"
{rows}
"#
    )
}

#[test]
fn the_nested_cellgov_layout_carries_the_floor_and_the_matrix() {
    let m = load(&nested_cellgov_with(
        "\n[[cellgov.bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n",
    ));
    assert_eq!(m.reference_key(), Some(reference()));
    assert_eq!(m.system_ver.as_deref(), Some(FLOOR));
    assert_eq!(m.matrix.len(), 2);
    assert_eq!(m.matrix[1].key.fw, "3.55");
}

/// `bench` is a root-level manifest table, so the ambiguity check
/// covers it.
#[test]
fn a_root_matrix_beside_a_nested_cellgov_block_is_refused_as_ambiguous() {
    let text = format!(
        "{}\n[[bench.matrix]]\nfw = \"3.55\"\ngame_ver = \"base\"\n",
        nested_cellgov_with("")
    );
    let err = refusal(&text);
    assert!(err.contains("ambiguous layout"), "{err}");
    assert!(err.contains("bench"), "{err}");
}

// -- a title built beside its manifest --

/// A manifest-relative manifest whose `[title]` ends in `title_tail`
/// and whose `[[bench.matrix]]` rows are `rows`.
fn manifest_relative_with(title_tail: &str, rows: &str) -> String {
    format!(
        r#"
[title]
content_id = "mt"
short_name = "mt"
display_name = "Micro test"
eboot_candidates = ["mt.elf"]
year = 2025
developer = "test-developer"
engine = "test-engine"
distribution = "microtest"
{title_tail}
[source]
kind = "manifest-relative"
path = "build"

[checkpoint]
kind = "process-exit"
{rows}
"#
    )
}

/// Only a firmware-shipped source drops the game-version axis, so a
/// manifest-relative title names a game version like any other title.
/// It has no PARAM.SFO, so it has no reference cell and needs no floor.
#[test]
fn a_manifest_relative_title_declares_cells_on_the_game_version_axis() {
    let m = load(&manifest_relative_with(
        "",
        "\n[[bench.matrix]]\nfw = \"4.91\"\ngame_ver = \"base\"\n",
    ));
    assert_eq!(m.matrix.len(), 1);
    assert_eq!(m.matrix[0].key.game_ver.as_deref(), Some(BASE_GAME_VER));
    assert_eq!(m.reference_key(), None);
    let err = refusal(&manifest_relative_with(
        "",
        "\n[[bench.matrix]]\nfw = \"4.91\"\n",
    ));
    assert!(err.contains("states no game_ver"), "{err}");
}

#[test]
fn a_manifest_relative_title_with_no_rows_declares_no_cells() {
    assert!(load(&manifest_relative_with("", "")).matrix.is_empty());
}

// -- the mirror --

/// A mirrored title that stops at `process-exit`. The title-level
/// pairing refusal stays quiet, so only a cell override reaches
/// `first-rsx-write`.
fn mirrored_with(rows: &str) -> String {
    format!(
        r#"
[title]
content_id = "NPAA00101"
short_name = "mirror-fixture"
display_name = "Mirrored cell fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "psn-hdd"
system_ver = "{FLOOR}"

[checkpoint]
kind = "process-exit"

[rsx]
mirror = true
{rows}
"#
    )
}

#[test]
fn a_row_cannot_override_its_way_into_the_checkpoint_the_mirror_makes_unreachable() {
    let err = TitleManifest::load_from_text(
        &mirrored_with(&format!(
            "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\n\
             checkpoint = {{ kind = \"first-rsx-write\" }}\n"
        )),
        origin(),
    )
    .expect_err("the mirror leaves the put-pointer write unable to fault")
    .to_string();
    assert!(err.contains("fw 4.93 x base"), "{err}");
    assert!(err.contains("first-rsx-write"), "{err}");
    assert!(err.contains("mirror"), "{err}");
}

#[test]
fn a_mirrored_title_accepts_a_row_overriding_to_a_reachable_checkpoint() {
    let m = TitleManifest::load_from_text(
        &mirrored_with(&format!(
            "\n[[bench.matrix]]\nfw = \"{REFERENCE_FIRMWARE}\"\ngame_ver = \"base\"\n\
             checkpoint = {{ kind = \"pc\", pc = \"0x10381ce8\" }}\n"
        )),
        origin(),
    )
    .expect("a pc checkpoint stays reachable under the mirror");
    assert_eq!(
        m.matrix[0].checkpoint,
        Some(CheckpointTrigger::Pc(0x1038_1ce8))
    );
}

// -- the floor's spelling, and the disc source --

mod floor_tests {
    use super::*;

    /// A disc-iso manifest whose `[title] system_ver` is `system_ver`
    /// and which declares no rows.
    fn disc_at(system_ver: Option<&str>) -> String {
        let system_ver = system_ver.map_or(String::new(), |v| format!("system_ver = \"{v}\"\n"));
        format!(
            r#"
[title]
content_id = "BCAA00100"
short_name = "cell-fixture"
display_name = "Disc cell fixture"
eboot_candidates = ["EBOOT.BIN"]
year = 2007
developer = "test-developer"
engine = "test-engine"
distribution = "disc-iso"
{system_ver}
[source]
kind = "disc"

[checkpoint]
kind = "first-rsx-write"
"#
        )
    }

    /// `01.5000` passes the store's path-component check, so without
    /// its own refusal it would record a floor no firmware directory
    /// names.
    #[test]
    fn a_system_ver_spelled_the_way_param_sfo_spells_it_is_refused_naming_the_key() {
        for (raw, key) in [
            ("01.5000", "1.50"),
            ("04.9300", "4.93"),
            ("10.0100", "10.01"),
        ] {
            let err = refusal(&hdd_at(Some(raw), ""));
            assert!(err.contains("system_ver"), "{err}");
            assert!(err.contains(&format!("{raw:?}")), "{err}");
            assert!(err.contains(&format!("{key:?}")), "{err}");
            assert!(err.contains("PS3_SYSTEM_VER"), "{err}");
        }
    }

    #[test]
    fn a_disc_title_declares_the_reference_cell_and_keeps_its_floor() {
        let m = load(&disc_at(Some(FLOOR)));
        assert_eq!(m.matrix.len(), 1);
        assert_eq!(m.matrix[0].key, reference());
        assert_eq!(m.reference_key(), Some(reference()));
        assert_eq!(m.system_ver.as_deref(), Some(FLOOR));
    }

    #[test]
    fn a_disc_title_with_no_system_ver_is_refused() {
        let err = refusal(&disc_at(None));
        assert!(err.contains("system_ver"), "{err}");
        assert!(err.contains("required"), "{err}");
    }
}
