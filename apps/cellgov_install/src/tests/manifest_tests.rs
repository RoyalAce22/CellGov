//! Firmware-manifest round-trip, canonical file ordering, and format-version gating.

use super::*;

fn sha(b: u8) -> Sha256 {
    Sha256([b; 32])
}

// Kept in sorted path order: `serialize_manifest` canonicalizes,
// so the round-trip test would otherwise compare canonical-vs-
// input and fail. New entries here must remain sorted.
fn sample_manifest() -> FirmwareManifest {
    FirmwareManifest {
        format_version: SUPPORTED_FORMAT_VERSION,
        firmware: FirmwareIdentity {
            image_version: "0x0004008500000000".into(),
            version: "4.85".into(),
            pup_sha256: sha(0x00),
        },
        files: vec![
            FirmwareFileEntry {
                path: "sys/external/libfs.sprx".into(),
                sha256: sha(0xAA),
                revision: 0x1c,
            },
            FirmwareFileEntry {
                path: "sys/external/liblv2.sprx".into(),
                sha256: sha(0xBB),
                revision: 0x1c,
            },
        ],
    }
}

#[test]
fn round_trip_preserves_every_field_and_serialises_deterministically() {
    let m = sample_manifest();
    let text = serialize_manifest(&m).expect("ser1");
    let again = serialize_manifest(&m).expect("ser2");
    assert_eq!(text, again, "two serialisations of one manifest differ");
    let parsed = parse_manifest(&text).expect("parse");
    assert_eq!(parsed, m);
}

#[test]
fn serialise_sorts_files_by_path_regardless_of_input_order() {
    let mut m = sample_manifest();
    let unsorted = vec![m.files[1].clone(), m.files[0].clone()];
    m.files = unsorted;
    let t_unsorted = serialize_manifest(&m).expect("ser");

    let m_sorted = sample_manifest();
    let t_sorted = serialize_manifest(&m_sorted).expect("ser");

    assert_eq!(t_unsorted, t_sorted);
}

#[test]
fn unsupported_format_version_errors_via_parse_manifest() {
    let mut m = sample_manifest();
    m.format_version = SUPPORTED_FORMAT_VERSION + 1;
    // Bypass the try_from gate by serialising the raw form
    // through toml::to_string against a struct that mirrors
    // RawManifest's shape.
    #[derive(Serialize)]
    struct Forged<'a> {
        format_version: u32,
        firmware: &'a FirmwareIdentity,
        files: &'a [FirmwareFileEntry],
    }
    let text = toml::to_string(&Forged {
        format_version: m.format_version,
        firmware: &m.firmware,
        files: &m.files,
    })
    .expect("forge");
    let err = parse_manifest(&text).unwrap_err();
    assert!(
        matches!(
            err,
            ManifestError::UnsupportedFormatVersion { found, expected }
                if found == SUPPORTED_FORMAT_VERSION + 1 && expected == SUPPORTED_FORMAT_VERSION
        ),
        "wrong refusal: {err:?}"
    );
}

/// A v1 manifest states no `[firmware] version`.
#[test]
fn a_manifest_from_the_schema_before_this_one_is_refused_by_its_version() {
    let text = "format_version = 1\n[firmware]\nimage_version = \"0x0004008200000000\"\n\
                pup_sha256 = \"00000000000000000000000000000000000000000000000000000000000000ff\"\n";
    let err = parse_manifest(text).unwrap_err();
    assert!(
        matches!(
            err,
            ManifestError::UnsupportedFormatVersion { found: 1, expected }
                if expected == SUPPORTED_FORMAT_VERSION
        ),
        "wrong refusal: {err:?}"
    );
    let msg = err.to_string();
    assert!(msg.contains("cellgov firmware install"), "{msg}");
}

#[test]
fn forged_other_version_via_direct_from_str_is_also_rejected() {
    // The try_from attribute makes the version check structural;
    // a caller bypassing parse_manifest and reaching for
    // toml::from_str directly gets the same rejection.
    let text = "format_version = 1\n[firmware]\nimage_version = \"x\"\nversion = \"4.85\"\npup_sha256 = \"00000000000000000000000000000000000000000000000000000000000000ff\"\n";
    let err = toml::from_str::<FirmwareManifest>(text).unwrap_err();
    assert!(
        err.to_string().contains("unsupported"),
        "expected version rejection from direct toml::from_str, got: {err}"
    );
}

#[test]
fn a_manifest_with_no_version_is_refused_by_name() {
    // The version is the key its store entry is installed under, so a
    // manifest that omits it names no entry.
    let text = format!(
        "format_version = {SUPPORTED_FORMAT_VERSION}\n[firmware]\nimage_version = \"x\"\npup_sha256 = \"{}\"\n",
        "00".repeat(32),
    );
    let err = parse_manifest(&text).unwrap_err();
    assert!(matches!(err, ManifestError::Toml(_)), "got {err:?}");
}

#[test]
fn a_version_that_is_not_a_store_directory_name_is_refused() {
    // A trailing dot is the Win32 case: `4.91.` and `4.91` would
    // normalize to one directory, so the two keys must not both parse.
    for bad in ["", ".4.91", "4.91.", "4 91", "4.91/x", "../4.91"] {
        let text = format!(
            "format_version = {SUPPORTED_FORMAT_VERSION}\n[firmware]\nimage_version = \"x\"\nversion = \"{bad}\"\npup_sha256 = \"{}\"\n",
            "00".repeat(32),
        );
        let err = parse_manifest(&text).unwrap_err();
        let inner = match err {
            ManifestError::Toml(e) => e.to_string(),
            other => panic!("expected a Toml-wrapped UnsafeVersion for {bad:?}, got {other:?}"),
        };
        assert!(
            inner.contains("is not usable as a store directory name"),
            "wrong message for {bad:?}: {inner}"
        );
    }
}

/// A v2 manifest with no files and the given `pup_sha256` text.
fn manifest_with_pup_sha256(pup_sha256: &str) -> String {
    format!(
        "format_version = 2\n[firmware]\nimage_version = \"x\"\nversion = \"4.85\"\npup_sha256 = \"{pup_sha256}\"\n"
    )
}

/// Each row: label, a manifest text that TOML decoding refuses.
fn toml_refusals() -> Vec<(&'static str, String)> {
    vec![
        (
            "malformed_toml_surfaces_as_toml_error",
            "not [valid".to_string(),
        ),
        (
            "missing_required_field_surfaces_as_toml_error",
            "format_version = 2\n".to_string(),
        ),
        (
            "uppercase_hex_is_rejected_at_parse_time",
            manifest_with_pup_sha256(&"AA".repeat(32)),
        ),
        (
            "short_hex_is_rejected_at_parse_time",
            manifest_with_pup_sha256("deadbeef"),
        ),
        (
            "non_hex_chars_are_rejected_at_parse_time",
            manifest_with_pup_sha256(&"g0".repeat(32)),
        ),
    ]
}

#[test]
fn every_undecodable_manifest_surfaces_as_a_toml_error() {
    let rows = toml_refusals();
    assert_eq!(rows.len(), 5);
    for (label, text) in rows {
        let got = parse_manifest(&text);
        assert!(
            matches!(got, Err(ManifestError::Toml(_))),
            "{label}: text {text:?}, got {got:?}"
        );
    }
}

#[test]
fn duplicate_path_is_rejected_at_parse_time() {
    let dup = "ee".repeat(32);
    let text = format!(
        r#"format_version = 2

[firmware]
image_version = "x"
version = "4.85"
pup_sha256 = "{}"

[[files]]
path = "a.sprx"
sha256 = "{dup}"
revision = 0

[[files]]
path = "a.sprx"
sha256 = "{dup}"
revision = 0
"#,
        "00".repeat(32),
    );
    let err = parse_manifest(&text).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("duplicate") && msg.contains("a.sprx"),
        "expected duplicate-path rejection, got: {msg}"
    );
}

/// Each row: label, path, post-decrypt digest, outcome against
/// `sample_manifest`.
const VERIFY_CASES: &[(&str, &str, [u8; 32], VerifyOutcome)] = &[
    (
        "verify_post_decrypt_match_returns_match",
        "sys/external/libfs.sprx",
        [0xAA; 32],
        VerifyOutcome::Match,
    ),
    (
        "verify_post_decrypt_unknown_path_returns_not_in_manifest",
        "sys/external/nope.sprx",
        [0u8; 32],
        VerifyOutcome::NotInManifest,
    ),
    (
        "verify_post_decrypt_wrong_digest_returns_mismatch",
        "sys/external/libfs.sprx",
        [0xFF; 32],
        VerifyOutcome::Mismatch {
            expected: [0xAA; 32],
            actual: [0xFF; 32],
        },
    ),
];

#[test]
fn verify_post_decrypt_answers_every_path_and_digest_case() {
    assert_eq!(VERIFY_CASES.len(), 3);
    let m = sample_manifest();
    for (label, path, digest, want) in VERIFY_CASES {
        let got = verify_post_decrypt(&m, path, digest);
        assert_eq!(
            &got, want,
            "{label}: path {path}, digest {:#04x}..",
            digest[0]
        );
    }
}

#[test]
fn files_table_can_be_empty() {
    // The cellgov firmware install pipeline does not contractually
    // guarantee at least one decrypted SPRX -- a PUP without APP
    // keys we recognise produces zero entries, and the manifest
    // should still round-trip rather than refuse to serialise.
    let m = FirmwareManifest {
        format_version: SUPPORTED_FORMAT_VERSION,
        firmware: FirmwareIdentity {
            image_version: "0x0001000000000000".into(),
            version: "1.00".into(),
            pup_sha256: sha(0x00),
        },
        files: Vec::new(),
    };
    let text = serialize_manifest(&m).expect("ser");
    let parsed = parse_manifest(&text).expect("parse");
    assert_eq!(parsed.files.len(), 0);
}

#[test]
fn manifest_verifier_rejects_empty_manifest() {
    // Schema permits empty files; verifier does not. Empty
    // would finish() Ok against zero verifications, which is
    // the trivially-true case we are ruling out.
    let m = FirmwareManifest {
        format_version: SUPPORTED_FORMAT_VERSION,
        firmware: FirmwareIdentity {
            image_version: "0x0001000000000000".into(),
            version: "1.00".into(),
            pup_sha256: sha(0x00),
        },
        files: Vec::new(),
    };
    assert_eq!(ManifestVerifier::new(&m).unwrap_err(), EmptyManifest);
}

#[test]
fn manifest_verifier_finish_succeeds_when_every_entry_matched() {
    let m = sample_manifest();
    let mut v = ManifestVerifier::new(&m).expect("non-empty");
    assert_eq!(
        v.verify_one("sys/external/libfs.sprx", &[0xAA; 32]),
        VerifyOutcome::Match
    );
    assert_eq!(
        v.verify_one("sys/external/liblv2.sprx", &[0xBB; 32]),
        VerifyOutcome::Match
    );
    assert!(v.finish().is_ok());
}

/// Extract the path from a single-element [`ManifestError::EntryUnverified`]
/// vec, panicking on any other shape; test-only.
fn single_unverified_path(errs: Vec<ManifestError>) -> String {
    assert_eq!(errs.len(), 1, "expected exactly one unmatched: {errs:?}");
    match errs.into_iter().next().unwrap() {
        ManifestError::EntryUnverified(p) => p,
        other => panic!("expected EntryUnverified, got {other:?}"),
    }
}

#[test]
fn manifest_verifier_finish_returns_unmatched_paths_in_manifest_order() {
    let m = sample_manifest();
    let mut v = ManifestVerifier::new(&m).expect("non-empty");
    assert_eq!(
        v.verify_one("sys/external/libfs.sprx", &[0xAA; 32]),
        VerifyOutcome::Match
    );
    let unmatched = v.finish().unwrap_err();
    assert_eq!(
        single_unverified_path(unmatched),
        "sys/external/liblv2.sprx"
    );
}

#[test]
fn manifest_verifier_mismatch_does_not_count_as_matched() {
    let m = sample_manifest();
    let mut v = ManifestVerifier::new(&m).expect("non-empty");
    // Wrong digest: returns Mismatch and does not flip matched[].
    assert!(matches!(
        v.verify_one("sys/external/libfs.sprx", &[0xFF; 32]),
        VerifyOutcome::Mismatch { .. }
    ));
    assert_eq!(
        v.verify_one("sys/external/liblv2.sprx", &[0xBB; 32]),
        VerifyOutcome::Match
    );
    let unmatched = v.finish().unwrap_err();
    assert_eq!(single_unverified_path(unmatched), "sys/external/libfs.sprx");
}

#[test]
fn manifest_verifier_unknown_path_is_not_in_manifest_and_does_not_count() {
    let m = sample_manifest();
    let mut v = ManifestVerifier::new(&m).expect("non-empty");
    assert_eq!(
        v.verify_one("sys/external/nope.sprx", &[0u8; 32]),
        VerifyOutcome::NotInManifest
    );
    assert_eq!(
        v.verify_one("sys/external/libfs.sprx", &[0xAA; 32]),
        VerifyOutcome::Match
    );
    let unmatched = v.finish().unwrap_err();
    assert_eq!(
        single_unverified_path(unmatched),
        "sys/external/liblv2.sprx"
    );
}

#[test]
fn sha256_of_matches_the_empty_input_vector() {
    // FIPS 180-4 empty-message digest; pins that sha256_of is plain
    // single-shot SHA-256 over the input bytes.
    let expected = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(Sha256(sha256_of(b"")).to_hex(), expected);
}
