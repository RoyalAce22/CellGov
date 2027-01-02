use cellgov_archive::{FIRMWARE, PUP};
use cellgov_testkit::scratch::scratch_labeled;

use super::*;

const FIRMWARE_TSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/reference/lv2/tables/firmware.tsv"
));

#[test]
fn a_written_table_reads_back_and_a_damaged_one_is_refused_by_its_path() {
    let dir = scratch_labeled("table_files_round_trip");
    let rendered = render(&FIRMWARE, Ok(FIRMWARE_TSV.to_string())).expect("rendered");
    write_table(&dir, &FIRMWARE, &rendered).expect("write");
    assert_eq!(read_text(&dir, &FIRMWARE).expect("read"), FIRMWARE_TSV);
    let rows = read_table(&dir, &FIRMWARE).expect("parse").rows;
    assert!(!rows.is_empty());
    assert_eq!(
        read_rows(&dir, &FIRMWARE, |table| Ok(table.rows.clone())).expect("rows"),
        rows
    );

    write_table(&dir, &FIRMWARE, "no header\n").expect("write");
    let damaged = read_table(&dir, &FIRMWARE);
    assert!(
        matches!(&damaged, Err(TableFileError::Parse { path, .. }) if *path == table_path(&dir, &FIRMWARE)),
        "{damaged:?}"
    );
    let absent = read_table(&dir, &PUP);
    assert!(
        matches!(&absent, Err(TableFileError::Read { path, .. }) if *path == table_path(&dir, &PUP)),
        "{absent:?}"
    );
}

#[test]
fn a_directory_with_only_some_of_the_tables_is_refused() {
    let dir = scratch_labeled("table_files_partial");
    let specs = [&FIRMWARE, &PUP];
    assert!(!all_present(&dir, &specs).expect("no table"));
    write_table(&dir, &FIRMWARE, FIRMWARE_TSV).expect("write");
    let partial = all_present(&dir, &specs).expect_err("one table");
    assert_eq!(
        partial.to_string(),
        format!(
            "existing tables are partial under {}; firmware.tsv, pup.tsv must all be present or all absent",
            dir.display()
        )
    );
    write_table(&dir, &PUP, "pup\n").expect("write");
    assert!(all_present(&dir, &specs).expect("both tables"));
}

#[test]
fn a_table_that_is_no_file_counts_as_present_and_is_refused() {
    let dir = scratch_labeled("table_files_no_file");
    let table = table_path(&dir, &PUP);
    std::fs::create_dir_all(&table).expect("a directory with the table's name");
    assert!(all_present(&dir, &[&PUP]).expect("a directory is there"));
    let read = read_table(&dir, &PUP);
    assert!(
        matches!(&read, Err(TableFileError::Read { path, .. }) if *path == table),
        "{read:?}"
    );
    let written = write_table(&dir, &PUP, "pup\n");
    assert!(
        matches!(&written, Err(TableFileError::Write { path, .. }) if *path == table),
        "{written:?}"
    );

    // No directory can be made below a file.
    let file = dir.join("file");
    std::fs::write(&file, "").expect("write");
    let below = write_table(&file, &PUP, "pup\n");
    assert!(
        matches!(&below, Err(TableFileError::CreateOutput { path, .. }) if *path == file.join("tables")),
        "{below:?}"
    );
}
