//! The digest-table parser's own tests, and the check that the committed
//! table lists every key the parity suites read.

#[path = "../common/digests.rs"]
mod table;
pub use table::*;

const A64: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B64: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// The message `f` panicked with; `what` names the input in failures.
///
/// # Panics
///
/// If `f` returned, or the refusal carried a non-string payload.
fn refusal<T>(what: &str, f: impl FnOnce() -> T + std::panic::UnwindSafe) -> String {
    let payload = std::panic::catch_unwind(f)
        .err()
        .unwrap_or_else(|| panic!("{what:?} was accepted"));
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| panic!("refusal of {what:?} carried a non-string payload"))
}

/// One refused input: the row name, the text it builds, and a needle
/// that the refusal message must contain.
type Refusal = (&'static str, fn() -> String, &'static str);

/// Rows whose key no parity suite reads yet.
///
/// `eboot/NPUA80068` was captured by the re-bless recipe alongside the
/// two the suites do read, but no suite installs SSHD's PKG, so its
/// install path is not held against RPCS3.
const CAPTURED_BUT_UNREAD: &[&str] = &["eboot/NPUA80068"];

#[test]
fn the_committed_table_parses_and_lists_every_key_a_parity_suite_reads() {
    let t = table();
    let firmware = reference_firmware(&t);
    for stem in FIRMWARE_MODULES {
        for key in [
            format!("decrypted_masked/{stem}"),
            format!("sprx/{firmware}/{stem}"),
        ] {
            assert!(t.contains_key(&key), "digests.txt is missing {key}");
        }
    }
    // NPUA80001 is read by parity_pkg, BCES00664 by parity_disc.
    for id in ["NPUA80001", "BCES00664"] {
        assert!(
            t.contains_key(&format!("eboot/{id}")),
            "digests.txt is missing eboot/{id}"
        );
    }
    for key in CAPTURED_BUT_UNREAD {
        assert!(t.contains_key(*key), "digests.txt is missing {key}");
    }
    // The byte count is what the parity suites hold a produced length
    // against, so a row carrying zero would assert nothing.
    for (key, row) in &t {
        assert!(row.bytes > 0, "digests.txt row {key} claims 0 bytes");
    }
}

#[test]
fn no_committed_module_row_names_a_module_outside_the_list() {
    let t = table();
    let sprx_prefix = format!("sprx/{}/", reference_firmware(&t));
    let mut module_rows = 0usize;
    for key in t.keys() {
        let stem = key
            .strip_prefix("decrypted_masked/")
            .or_else(|| key.strip_prefix(sprx_prefix.as_str()));
        if let Some(stem) = stem {
            assert!(
                FIRMWARE_MODULES.contains(&stem),
                "digests.txt row {key} names a module outside FIRMWARE_MODULES"
            );
            module_rows += 1;
        }
    }
    assert!(module_rows > 0, "digests.txt carries no module row");
}

#[test]
fn an_uppercase_digest_row_folds_to_the_lowercase_the_comparison_produces() {
    let text = format!("{}  eboot/X  4\n", A64.to_ascii_uppercase());
    assert_eq!(parse_table(&text, "t")["eboot/X"].sha256, A64);
}

#[test]
fn crlf_rows_and_trailing_whitespace_parse_the_same_as_bare_newlines() {
    let text = format!("# c\r\n{A64}  eboot/X  4  \r\n\r\n{B64}\teboot/Y\t8\r\n");
    let t = parse_table(&text, "t");
    assert_eq!(t["eboot/X"].sha256, A64);
    assert_eq!(t["eboot/X"].bytes, 4);
    assert_eq!(t["eboot/Y"].sha256, B64);
    assert_eq!(t["eboot/Y"].bytes, 8);
}

/// Each table text that [`parse_table`] must refuse.
///
/// The `digest column` rows end with the case that the length half of
/// the check cannot see: 64 characters, none of them hex.
const ROW_REFUSALS: &[Refusal] = &[
    (
        "repeated key",
        || format!("{A64}  eboot/X  4\n{B64}  eboot/X  4\n"),
        "appears more than once",
    ),
    (
        "digest column \"deadbeef\"",
        || "deadbeef  eboot/X  4\n".to_owned(),
        "is not 64 hex characters",
    ),
    (
        "digest column \"zz\"",
        || "zz  eboot/X  4\n".to_owned(),
        "is not 64 hex characters",
    ),
    (
        "digest column of 63 hex characters",
        || format!("{}  eboot/X  4\n", &A64[..63]),
        "is not 64 hex characters",
    ),
    (
        "digest column of 65 hex characters",
        || format!("{A64}a  eboot/X  4\n"),
        "is not 64 hex characters",
    ),
    (
        "digest column of 64 non-hex characters",
        || format!("{}  eboot/X  4\n", "z".repeat(64)),
        "is not 64 hex characters",
    ),
    (
        "line carrying only a digest",
        || format!("{A64}\n"),
        "malformed digest line",
    ),
    (
        "row missing the byte count",
        || format!("{A64}  eboot/X\n"),
        "malformed digest line",
    ),
    (
        "byte count \"4a\"",
        || format!("{A64}  eboot/X  4a\n"),
        "is not a number",
    ),
    (
        "byte count \"-1\"",
        || format!("{A64}  eboot/X  -1\n"),
        "is not a number",
    ),
    (
        "byte count \"0x10\"",
        || format!("{A64}  eboot/X  0x10\n"),
        "is not a number",
    ),
    (
        "byte count \"4.0\"",
        || format!("{A64}  eboot/X  4.0\n"),
        "is not a number",
    ),
    (
        "fourth column",
        || format!("{A64}  eboot/X  4  extra\n"),
        "fourth column",
    ),
    (
        "no data rows",
        || "# only a comment\n".to_owned(),
        "lists no digests",
    ),
];

#[test]
fn each_malformed_table_is_refused_with_its_reason() {
    assert_eq!(ROW_REFUSALS.len(), 14, "ROW_REFUSALS lost or gained a row");
    for &(name, text, needle) in ROW_REFUSALS {
        let text = text();
        let msg = refusal(&format!("row {name}: {text}"), || parse_table(&text, "t"));
        assert!(
            msg.contains(needle),
            "row {name}: text {text:?} was refused with {msg:?}, expected {needle:?}"
        );
    }
}

mod reference_firmware_rows {
    use super::{parse_table, reference_firmware, refusal, Refusal, A64, B64};

    #[test]
    fn the_version_comes_from_the_sprx_rows_alone() {
        let text = format!(
            "{A64}  eboot/X  4\n{A64}  decrypted_masked/libfs  8\n\
             {B64}  sprx/4.93/libfs  4\n{B64}  sprx/4.93/libio  4\n"
        );
        assert_eq!(reference_firmware(&parse_table(&text, "t")), "4.93");
    }

    /// Each parsed table that [`reference_firmware`] must refuse.
    const FIRMWARE_REFUSALS: &[Refusal] = &[
        (
            "sprx rows naming two versions",
            || format!("{A64}  sprx/4.92/libfs  4\n{B64}  sprx/4.93/libio  4\n"),
            "\"4.92\", \"4.93\"",
        ),
        (
            "no sprx row",
            || format!("{A64}  decrypted_masked/libfs  8\n"),
            "no sprx/<version>/<module> row",
        ),
        (
            "sprx key \"sprx/libfs\"",
            || format!("{A64}  sprx/libfs  4\n"),
            "does not name sprx/<version>/<module>",
        ),
        (
            "sprx key \"sprx//libfs\"",
            || format!("{A64}  sprx//libfs  4\n"),
            "does not name sprx/<version>/<module>",
        ),
        (
            "sprx key \"sprx/4.93/\"",
            || format!("{A64}  sprx/4.93/  4\n"),
            "does not name sprx/<version>/<module>",
        ),
        (
            "sprx key \"sprx/4.93/a/b\"",
            || format!("{A64}  sprx/4.93/a/b  4\n"),
            "does not name sprx/<version>/<module>",
        ),
    ];

    #[test]
    fn each_table_with_no_single_firmware_is_refused_with_its_reason() {
        assert_eq!(
            FIRMWARE_REFUSALS.len(),
            6,
            "FIRMWARE_REFUSALS lost or gained a row"
        );
        for &(name, text, needle) in FIRMWARE_REFUSALS {
            let text = text();
            let t = parse_table(&text, "t");
            let msg = refusal(&format!("row {name}: {text}"), || reference_firmware(&t));
            assert!(
                msg.contains(needle),
                "row {name}: text {text:?} was refused with {msg:?}, expected {needle:?}"
            );
        }
    }
}
