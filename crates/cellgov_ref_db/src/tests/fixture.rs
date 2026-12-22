//! A private copy of the archive inputs for tests that replace the database.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use cellgov_testkit::scratch::{scratch_labeled, ScratchDir};

use crate::source::{census_files, plan, schema_files, LV2, SOURCES};

pub(crate) fn reference() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference")
}

pub(crate) fn fixture() -> ScratchDir {
    let dir = scratch_labeled("reference_db");
    let root = reference();
    let census = census_files(&root, LV2.name).unwrap();
    let tags = fs::read_to_string(root.join("facts/tables/tag.tsv")).unwrap();
    let syscalls: BTreeSet<_> = tags
        .lines()
        .filter_map(|line| {
            line.strip_prefix("syscall:")?
                .split_once('\t')
                .map(|(n, _)| n)
        })
        .collect();
    for file in schema_files(SOURCES) {
        let dest = dir.join(&file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(root.join(file), dest).unwrap();
    }
    for table in plan(SOURCES, &census).unwrap() {
        for file in table.files {
            let dest = dir.join(&file);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let src = root.join(file);
            // Keep all foreign key targets. Bound the large leaf tables per input file.
            if matches!(
                table.spec.name,
                "caller"
                    | "caller_unresolved"
                    | "census"
                    | "gate"
                    | "reach"
                    | "subentry"
                    | "stub"
                    | "presence"
                    | "hypercall_site"
            ) {
                let mut sample = String::new();
                let presence = table.spec.name == "presence";
                let limit = if presence { usize::MAX } else { 5 };
                for (index, line) in BufReader::new(File::open(src).unwrap())
                    .lines()
                    .take(limit)
                    .enumerate()
                {
                    let line = line.unwrap();
                    if index >= 5 && !syscalls.contains(line.split_once('\t').unwrap().0) {
                        continue;
                    }
                    sample.push_str(&line);
                    sample.push('\n');
                }
                fs::write(dest, sample).unwrap();
            } else {
                fs::copy(src, dest).unwrap();
            }
        }
    }
    dir
}
