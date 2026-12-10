use cellgov_testkit::scratch::scratch;

use super::*;

#[test]
fn the_gap_class_is_the_second_field_of_the_row_that_names_the_id() {
    let root = scratch();
    let suite_dir = root.join(MICRO_DIR);
    std::fs::create_dir_all(&suite_dir).unwrap();
    std::fs::write(
        suite_dir.join(GAPS_FILE),
        "name\tclass\treason\tissue\n\
         probe_a\tnot-portable\thangs the console\t-\n\
         probe_b\tno-frame\twrites no frame\t-\n",
    )
    .unwrap();
    let suite = MicroSuite::at(&root);
    for (id, class) in [
        ("name", None),
        ("probe", None),
        ("probe_a", Some("not-portable")),
        ("probe_b", Some("no-frame")),
    ] {
        assert_eq!(suite.gap_class(id).unwrap().as_deref(), class, "{id}");
    }
}

#[test]
fn a_gap_ledger_that_does_not_read_is_an_io_error() {
    let root = scratch();
    let suite = MicroSuite::at(&root);
    assert!(matches!(
        suite.gap_class("probe_a"),
        Err(SuiteError::Io { .. })
    ));
}
