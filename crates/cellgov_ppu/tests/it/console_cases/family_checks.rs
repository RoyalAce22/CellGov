//! The family checks: each family's committed header is its cases
//! rendered, and each case reads as a one-case table.

use super::{families, render_family, table};

#[test]
fn each_family_header_is_its_cases_rendered() {
    let regenerate = std::env::var_os("CELLGOV_REGENERATE").is_some();
    let families = families();
    assert!(!families.is_empty(), "the suite holds no family");
    for (dir, cases) in families {
        let family = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("{}: no UTF-8 name", dir.display()));
        let rows: Vec<_> = cases
            .iter()
            .map(|case| {
                let row = case.row.clone().expect("a family case has a row");
                (row, table(&case.id))
            })
            .collect();
        let want = render_family(family, &rows);
        let path = dir.join("ppu/cases.h");
        if regenerate {
            std::fs::write(&path, &want).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
        let have =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            have == want,
            "{}: stale; rerun with CELLGOV_REGENERATE=1",
            path.display()
        );
    }
}

#[test]
fn each_family_case_is_a_one_case_table() {
    let mut cases = 0;
    for case in families().into_values().flatten() {
        cases += 1;
        let table = table(&case.id);
        assert_eq!(table.len(), 1, "{}", case.id);
        assert_eq!(Some(&table[0].id), case.row.as_ref(), "{}", case.id);
    }
    assert!(cases > 0, "the suite holds no family case");
}
