//! The `[ps3]` table: the defaults with and without the table, the
//! derived result file, and the refusals for a non-portable test with no
//! reason and for a volatile or identity range outside its region.

use super::*;

/// A manifest with one 16-byte region named `result`, plus `ps3` verbatim.
fn manifest_with(ps3: &str) -> Result<Manifest, ManifestError> {
    parse(&format!(
        r#"
[test]
name = "widget"

[observe]
memory_regions = [
  {{ name = "result", addr = 256, size = 16 }},
]

[expect]
outcome = "completed"

{ps3}
"#
    ))
}

fn assert_defaults(m: &Manifest, case: &str) {
    assert_eq!(m.ps3.appid, "CGOV00001", "{case}");
    assert_eq!(m.ps3.timeout_ms, 30_000, "{case}");
    assert_eq!(m.ps3.result_file, None, "{case}");
    assert_eq!(m.result_file_name(), "cgov_widget.bin", "{case}");
    assert!(m.ps3.portable, "{case}");
    assert_eq!(m.ps3.not_portable_reason, None, "{case}");
    assert!(m.ps3.files.is_empty(), "{case}");
    assert!(m.ps3.volatile.is_empty(), "{case}");
    assert!(m.ps3.identity.is_empty(), "{case}");
}

#[test]
fn no_table_and_an_empty_table_take_every_default() {
    const CASES: &[(&str, &str)] = &[("no [ps3] table", ""), ("an empty [ps3] table", "[ps3]")];
    assert_eq!(CASES.len(), 2);
    for &(case, ps3) in CASES {
        let m = manifest_with(ps3).unwrap_or_else(|e| panic!("{case}: {ps3:?}: {e:?}"));
        assert_defaults(&m, case);
    }
}

#[test]
fn a_full_table_parses() {
    let m = manifest_with(
        r#"
[ps3]
appid = "CGOV00002"
timeout_ms = 5000
result_file = "widget_out.bin"
portable = false
not_portable_reason = "needs a second SPU thread group"
files = ["spu_main.elf", "child.self"]
volatile = [
  { region = "result", offset = 12, size = 4, reason = "retry counter" },
]
"#,
    )
    .expect("parse");
    assert_eq!(m.ps3.appid, "CGOV00002");
    assert_eq!(m.ps3.timeout_ms, 5000);
    assert_eq!(m.ps3.result_file.as_deref(), Some("widget_out.bin"));
    assert_eq!(m.result_file_name(), "widget_out.bin");
    assert!(!m.ps3.portable);
    assert_eq!(
        m.ps3.not_portable_reason.as_deref(),
        Some("needs a second SPU thread group")
    );
    assert_eq!(m.ps3.files, vec!["spu_main.elf", "child.self"]);
    assert_eq!(
        m.ps3.volatile,
        vec![RegionRange {
            region: "result".to_string(),
            offset: 12,
            size: 4,
            reason: "retry counter".to_string(),
        }]
    );
}

#[test]
fn portable_false_needs_a_reason() {
    let err = manifest_with("[ps3]\nportable = false").expect_err("refused");
    assert!(
        matches!(err, ManifestError::NotPortableWithoutReason),
        "{err:?}"
    );
    let m = manifest_with("[ps3]\nportable = false\nnot_portable_reason = \"no RSX on the bench\"")
        .expect("a reason makes it whole");
    assert!(!m.ps3.portable);
}

#[test]
fn a_volatile_range_must_name_a_declared_region() {
    let err = manifest_with(
        r#"[ps3]
volatile = [{ region = "header", offset = 0, size = 4, reason = "x" }]"#,
    )
    .expect_err("refused");
    match err {
        ManifestError::RangeRegionUnknown {
            list,
            index,
            region,
        } => {
            assert_eq!(list, "volatile");
            assert_eq!(index, 0);
            assert_eq!(region, "header");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_volatile_range_ending_at_the_region_end_is_accepted_and_one_past_it_is_refused() {
    let m = manifest_with(
        r#"[ps3]
volatile = [{ region = "result", offset = 12, size = 4, reason = "x" }]"#,
    )
    .expect("offset 12 + 4 bytes ends at byte 16");
    assert_eq!(m.ps3.volatile.len(), 1);

    let err = manifest_with(
        r#"[ps3]
volatile = [
  { region = "result", offset = 0, size = 4, reason = "x" },
  { region = "result", offset = 12, size = 5, reason = "y" },
]"#,
    )
    .expect_err("refused");
    match err {
        ManifestError::RangeOutsideRegion {
            list,
            index,
            region,
            offset,
            size,
            region_size,
        } => {
            assert_eq!(list, "volatile");
            assert_eq!(index, 1);
            assert_eq!(region, "result");
            assert_eq!(offset, 12);
            assert_eq!(size, 5);
            assert_eq!(region_size, 16);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_volatile_range_whose_end_overflows_is_refused_not_wrapped() {
    let err = manifest_with(
        r#"[ps3]
volatile = [{ region = "result", offset = 18446744073709551615, size = 1, reason = "x" }]"#,
    )
    .expect_err("refused");
    assert!(
        matches!(
            err,
            ManifestError::RangeOutsideRegion {
                offset: u64::MAX,
                size: 1,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn an_empty_volatile_range_is_refused() {
    let err = manifest_with(
        r#"[ps3]
volatile = [{ region = "result", offset = 4, size = 0, reason = "x" }]"#,
    )
    .expect_err("refused");
    assert!(
        matches!(
            err,
            ManifestError::RangeEmpty {
                list: "volatile",
                index: 0,
                ..
            }
        ),
        "{err:?}"
    );
}

/// The console view of a manifest with one 16-byte region named
/// `result` at guest address `addr`, plus `ps3` verbatim.
fn console_with(addr: u64, ps3: &str) -> Result<ConsoleManifest, ManifestError> {
    parse_console(&format!(
        r#"
[test]
name = "widget"

[observe]
memory_regions = [
  {{ name = "result", addr = {addr}, size = 16 }},
]

[expect]
outcome = "completed"

[ps3]
{ps3}
"#
    ))
}

#[test]
fn identity_ranges_parse_to_guest_addresses_and_each_bad_one_is_refused() {
    type Check = fn(&ManifestError) -> bool;
    let refusals: [(&str, u64, &str, Check); 5] = [
        (
            "an empty range",
            256,
            r#"identity = [{ region = "result", offset = 4, size = 0, reason = "x" }]"#,
            |e| {
                matches!(
                    e,
                    ManifestError::RangeEmpty {
                        list: "identity",
                        index: 0,
                        ..
                    }
                )
            },
        ),
        (
            "a range whose end address passes u64::MAX",
            u64::MAX - 15,
            r#"identity = [{ region = "result", offset = 15, size = 1, reason = "x" }]"#,
            |e| matches!(e, ManifestError::IdentityRangeAddressOverflow { index: 0 }),
        ),
        (
            "a range past its region",
            256,
            r#"identity = [{ region = "result", offset = 12, size = 5, reason = "x" }]"#,
            |e| {
                matches!(
                    e,
                    ManifestError::RangeOutsideRegion {
                        list: "identity",
                        index: 0,
                        ..
                    }
                )
            },
        ),
        (
            "a range of an undeclared region",
            256,
            r#"identity = [{ region = "header", offset = 0, size = 4, reason = "x" }]"#,
            |e| {
                matches!(
                    e,
                    ManifestError::RangeRegionUnknown {
                        list: "identity",
                        index: 0,
                        ..
                    }
                )
            },
        ),
        (
            "two overlapping ranges",
            256,
            r#"identity = [
  { region = "result", offset = 0, size = 6, reason = "mac" },
  { region = "result", offset = 8, size = 4, reason = "x" },
  { region = "result", offset = 5, size = 2, reason = "y" },
]"#,
            |e| {
                matches!(
                    e,
                    ManifestError::IdentityRangesOverlap {
                        first: 0,
                        second: 2
                    }
                )
            },
        ),
    ];
    for (case, addr, ps3, check) in refusals {
        let err = console_with(addr, ps3).expect_err(case);
        assert!(check(&err), "{case}: {err:?}");
    }

    let m = console_with(
        256,
        r#"identity = [
  { region = "result", offset = 0, size = 6, reason = "mac" },
  { region = "result", offset = 6, size = 4, reason = "idps word" },
]"#,
    )
    .expect("two adjacent ranges");
    assert_eq!(m.identity_guest_ranges(), [256..262, 262..266]);
    let descending = console_with(
        256,
        r#"identity = [
  { region = "result", offset = 6, size = 4, reason = "idps word" },
  { region = "result", offset = 0, size = 6, reason = "mac" },
]"#,
    )
    .expect("two adjacent ranges declared in descending order");
    assert_eq!(descending.identity_guest_ranges(), [262..266, 256..262]);
    let edge = console_with(
        u64::MAX - 16,
        r#"identity = [{ region = "result", offset = 15, size = 1, reason = "x" }]"#,
    )
    .expect("a range whose end address is u64::MAX");
    let last_byte = u64::MAX - 1..u64::MAX;
    assert_eq!(edge.identity_guest_ranges(), [last_byte]);
}

/// Needs a second region, which `console_with` does not declare.
#[test]
fn an_identity_range_another_region_also_covers_is_refused() {
    let with_second = |second: &str| {
        parse_console(&format!(
            r#"
[test]
name = "widget"

[observe]
memory_regions = [
  {{ name = "result", addr = 256, size = 16 }},
  {second},
]

[expect]
outcome = "completed"

[ps3]
identity = [{{ region = "result", offset = 4, size = 6, reason = "mac" }}]
"#
        ))
    };
    for (case, second) in [
        (
            "the same addresses in another space",
            r#"{ name = "child", space = 1, addr = 256, size = 16 }"#,
        ),
        (
            "a window over the range's last byte",
            r#"{ name = "child", addr = 265, size = 4 }"#,
        ),
    ] {
        let err = with_second(second).expect_err(case);
        assert!(
            matches!(
                &err,
                ManifestError::IdentityRangeAliased { index: 0, region } if region == "child"
            ),
            "{case}: {err:?}"
        );
    }
    for (case, second) in [
        (
            "a region that ends at the range's start",
            r#"{ name = "child", addr = 256, size = 4 }"#,
        ),
        (
            "a region that starts at the range's end",
            r#"{ name = "child", addr = 266, size = 4 }"#,
        ),
    ] {
        let m = with_second(second).expect(case);
        let declared = 260..266;
        assert_eq!(m.identity_guest_ranges(), [declared], "{case}");
    }
}

#[test]
fn a_zero_budget_is_refused() {
    let err = manifest_with("[ps3]\ntimeout_ms = 0").expect_err("refused");
    assert!(matches!(err, ManifestError::ZeroTimeout), "{err:?}");
    let m = manifest_with("[ps3]\ntimeout_ms = 1").expect("one millisecond is a budget");
    assert_eq!(m.ps3.timeout_ms, 1);
}

#[test]
fn a_file_name_that_could_leave_its_directory_is_refused() {
    for (table, field, value) in [
        ("[ps3]\nresult_file = \"\"", "result_file", ""),
        (
            "[ps3]\nresult_file = \"../out.bin\"",
            "result_file",
            "../out.bin",
        ),
        (
            "[ps3]\nfiles = [\"spu_main.elf\", \"sub\\\\x.elf\"]",
            "files",
            "sub\\x.elf",
        ),
        ("[ps3]\nfiles = [\"..\"]", "files", ".."),
        ("[ps3]\nappid = \"CGOV00001/x\"", "appid", "CGOV00001/x"),
        ("[ps3]\nappid = \"\"", "appid", ""),
    ] {
        let err = manifest_with(table).expect_err(table);
        match err {
            ManifestError::NotABareName {
                field: got_field,
                value: got_value,
            } => {
                assert_eq!(got_field, field, "{table}");
                assert_eq!(got_value, value, "{table}");
            }
            other => panic!("{table}: {other:?}"),
        }
    }
    let m = manifest_with("[ps3]\nresult_file = \"out.bin\"\nfiles = [\"a.elf\", \"b.self\"]")
        .expect("bare names pass");
    assert_eq!(m.ps3.files, vec!["a.elf", "b.self"]);
}

#[test]
fn an_unknown_field_in_the_table_is_a_parse_error() {
    let err = manifest_with("[ps3]\ntimeout = 5000").expect_err("refused");
    assert!(matches!(err, ManifestError::Parse(_)), "{err:?}");
    let err = manifest_with(
        r#"[ps3]
volatile = [{ region = "result", offset = 0, size = 4, why = "x" }]"#,
    )
    .expect_err("refused");
    assert!(matches!(err, ManifestError::Parse(_)), "{err:?}");
}

/// The boot-run shape of `[cellgov]`: a title table, no `scenario`.
const TITLE_BOOT_MANIFEST: &str = r#"
[test]
name = "widget"

[observe]
memory_regions = [
  { name = "result", addr = 256, size = 16 },
]

[expect]
outcome = "completed"

[cellgov.title]
short_name = "widget"
display_name = "widget microtest"
eboot_candidates = ["widget.elf"]

[cellgov.source]
kind = "manifest-relative"
path = "build"

[ps3]
files = ["spu_main.elf"]
"#;

#[test]
fn the_console_view_reads_a_title_boot_manifest_the_full_parser_refuses() {
    let err = parse(TITLE_BOOT_MANIFEST).expect_err("no scenario");
    assert!(matches!(err, ManifestError::Parse(_)), "{err:?}");
    let m = parse_console(TITLE_BOOT_MANIFEST).expect("the console view skips [cellgov]");
    assert_eq!(m.test.name, "widget");
    assert_eq!(m.observe.memory_regions.len(), 1);
    assert!(matches!(m.expect.outcome, OutcomeField::Completed));
    assert_eq!(m.ps3.files, vec!["spu_main.elf"]);
    assert_eq!(m.result_file_name(), "cgov_widget.bin");
}

#[test]
fn the_console_view_applies_the_same_refusals_and_defaults() {
    let m = parse_console(&TITLE_BOOT_MANIFEST.replace("files = [\"spu_main.elf\"]", ""))
        .expect("parse");
    assert_eq!(m.ps3.appid, "CGOV00001");
    assert_eq!(m.ps3.timeout_ms, 30_000);
    assert!(m.ps3.files.is_empty());

    let err = parse_console(&TITLE_BOOT_MANIFEST.replace(
        "files = [\"spu_main.elf\"]",
        "volatile = [{ region = \"result\", offset = 16, size = 1, reason = \"x\" }]",
    ))
    .expect_err("refused");
    assert!(
        matches!(err, ManifestError::RangeOutsideRegion { offset: 16, .. }),
        "{err:?}"
    );
    let err = parse_console(
        &TITLE_BOOT_MANIFEST.replace("files = [\"spu_main.elf\"]", "portable = false"),
    )
    .expect_err("refused");
    assert!(
        matches!(err, ManifestError::NotPortableWithoutReason),
        "{err:?}"
    );
}

#[test]
fn the_refusals_name_the_range_and_the_region() {
    let err = manifest_with(
        r#"[ps3]
volatile = [{ region = "result", offset = 12, size = 5, reason = "x" }]"#,
    )
    .expect_err("refused");
    assert_eq!(
        err.to_string(),
        "manifest [ps3]: volatile range 0 at offset 12 of 5 bytes runs past region \"result\" of 16 bytes"
    );
}
