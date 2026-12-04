//! The title-digest manifest's well-formedness, over the committed rows
//! and over each refused shape.

#[path = "../common/title_digests.rs"]
mod manifest;
pub use manifest::*;

/// The message [`assert_well_formed`] refused `rows` with; `what` names
/// the input in failures.
///
/// # Panics
///
/// If the rows were accepted, or the refusal carried a non-string
/// payload.
fn refusal_message(what: &str, rows: &str) -> String {
    let titles = parse(rows, "t");
    let payload = std::panic::catch_unwind(|| assert_well_formed(&titles))
        .err()
        .unwrap_or_else(|| panic!("assert_well_formed accepted {what}: {rows:?}"));
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| panic!("the refusal of {what} carried a non-string payload"))
}

const A64: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B64: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn the_committed_manifest_parses_and_every_row_is_well_formed() {
    let titles = load();
    assert_well_formed(&titles);
    assert!(
        titles.iter().any(TitleDigest::is_rpcs3_reference),
        "{} pins no npdrm row, so nothing in it is held against RPCS3",
        manifest_path().display()
    );
}

/// One `app` row with `unmasked_sha256 = A64`, plus `extra` lines.
fn app_row(extra: &str) -> String {
    format!(
        "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"app\"\n\
         unmasked_sha256 = \"{A64}\"\n{extra}"
    )
}

/// One `app` row whose `unmasked_sha256` is `hash`.
fn app_row_hashed(hash: &str) -> String {
    format!(
        "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"app\"\n\
         unmasked_sha256 = \"{hash}\"\n"
    )
}

/// One refused manifest: the row name, the manifest text it builds, and
/// a needle that the refusal message must contain.
type Refusal = (&'static str, fn() -> String, &'static str);

/// Each manifest that [`assert_well_formed`] must refuse.
///
/// An npdrm row whose two hashes coincide makes the masked fallback a
/// second copy of the unmasked check.
const MANIFEST_REFUSALS: &[Refusal] = &[
    (
        "repeated content_id",
        || {
            format!(
                "{}[[title]]\ncontent_id = \"X\"\ndisplay = \"X2\"\nkey = \"app\"\n\
                 unmasked_sha256 = \"{B64}\"\n",
                app_row("")
            )
        },
        "more than once",
    ),
    (
        "unknown key",
        || {
            format!(
                "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"disc\"\n\
                 unmasked_sha256 = \"{A64}\"\n"
            )
        },
        "unknown key",
    ),
    (
        "npdrm row missing masked_sha256",
        || {
            format!(
                "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"npdrm\"\n\
                 rap_filename = \"x.rap\"\nunmasked_sha256 = \"{A64}\"\n"
            )
        },
        "requires masked_sha256",
    ),
    (
        "npdrm row missing rap_filename",
        || {
            format!(
                "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"npdrm\"\n\
                 unmasked_sha256 = \"{A64}\"\nmasked_sha256 = \"{B64}\"\n"
            )
        },
        "requires rap_filename",
    ),
    (
        "npdrm row whose masked hash repeats the unmasked one",
        || {
            format!(
                "[[title]]\ncontent_id = \"X\"\ndisplay = \"X\"\nkey = \"npdrm\"\n\
                 rap_filename = \"x.rap\"\nunmasked_sha256 = \"{A64}\"\n\
                 masked_sha256 = \"{A64}\"\n"
            )
        },
        "equals unmasked_sha256",
    ),
    (
        "app row carrying masked_sha256",
        || app_row(&format!("masked_sha256 = \"{B64}\"\n")),
        "never read",
    ),
    (
        "app row carrying rap_filename",
        || app_row("rap_filename = \"x.rap\"\n"),
        "never read",
    ),
    (
        "hash \"deadbeef\"",
        || app_row_hashed("deadbeef"),
        "hex must be 64 chars",
    ),
    (
        "hash of 63 hex characters",
        || app_row_hashed(&A64[..63]),
        "hex must be 64 chars",
    ),
    (
        "hash of 65 hex characters",
        || app_row_hashed(&format!("{A64}a")),
        "hex must be 64 chars",
    ),
    (
        "hash of 64 non-hex characters",
        || app_row_hashed(&A64.replace('a', "z")),
        "invalid hex byte",
    ),
    ("no rows", || "title = []\n".to_owned(), "at least one"),
];

#[test]
fn each_malformed_manifest_is_refused_with_its_reason() {
    assert_eq!(
        MANIFEST_REFUSALS.len(),
        12,
        "MANIFEST_REFUSALS lost or gained a row"
    );
    for &(name, rows, needle) in MANIFEST_REFUSALS {
        let rows = rows();
        let msg = refusal_message(&format!("row {name}"), &rows);
        assert!(
            msg.contains(needle),
            "row {name}: manifest {rows:?} was refused with {msg:?}, expected {needle:?}"
        );
    }
}
