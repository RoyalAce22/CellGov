use cellgov_testkit::scratch::scratch_labeled;

use super::*;

#[test]
fn a_command_refuses_while_any_table_has_an_old_text() {
    let change = Change::AddTag {
        tag: "topic:new".to_string(),
        description: "A subject.".to_string(),
    };
    for table in [&TAG, &FACT, &FACT_CITATION, &FACT_TAG] {
        // The directory holds no table, so a command that passes the refusal fails to read one.
        let reference = scratch_labeled("facts_old_text");
        let path = table_path(&reference.join("facts"), table);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(old_text_path(&path), "old\n").unwrap();
        for outcome in [apply(&reference, &change), check(&reference)] {
            assert!(
                matches!(
                    &outcome,
                    Err(FactTablesError::Replace(ReplaceFilesError::OldTextKept { paths }))
                        if *paths == [path.clone()]
                ),
                "{}: {outcome:?}",
                table.name
            );
        }
    }
}
