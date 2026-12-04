//! The suite entry of a `--manifest` path: a relative path resolves
//! against the base directory before the family check reads its parent.

use std::path::{Path, PathBuf};

use cellgov_observation::manifest;
use cellgov_observation::micro_suite::{CASES_FILE, FAMILY_TABLE};

use super::*;
use crate::memory_console::package_on_disk;

/// A family of two cases, `fam_probe_one` and `fam_probe_two`, in
/// `root`; returns the family's directory.
fn family_on_disk(root: &Path) -> PathBuf {
    let dir = root.join("fam_probe");
    std::fs::create_dir_all(&dir).expect("family dir");
    std::fs::write(
        dir.join(MANIFEST_FILE),
        format!(
            "[test]\nname = \"fam_probe\"\n\n{FAMILY_TABLE}\n\n[observe]\n\
             memory_regions = [{{ name = \"result\", addr = 0, size = 8 }}]\n\n\
             [expect]\noutcome = \"completed\"\n"
        ),
    )
    .expect("manifest");
    std::fs::write(
        dir.join(CASES_FILE),
        "id\tasm\twords\tinputs\trecord\tmay_end_process\n\
         one\tnop\t0x60000000\t-\t-\t1\n\
         two\tnop\t0x60000000\t-\t-\t1\n",
    )
    .expect("cases");
    dir
}

/// The refusal of the family in `family` named by `relative`, resolved
/// against `family`.
fn family_refusal(family: &Path, relative: &str) -> String {
    let manifest = manifest::load_console(&family.join(MANIFEST_FILE)).expect("manifest");
    match manifest_entry_from(Path::new(relative), family, &manifest) {
        Err(RunnerPs3Error::Usage(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bare_manifest_name_in_a_family_directory_is_refused_as_a_family() {
    let scratch = cellgov_testkit::scratch::scratch();
    let family = family_on_disk(&scratch);
    assert_eq!(
        family_refusal(&family, "manifest.toml"),
        "manifest.toml declares a family of 2 cases; name one with --case, such as --case \
         fam_probe_one"
    );
}

#[test]
fn a_dot_relative_manifest_in_a_family_directory_is_refused_as_a_family() {
    let scratch = cellgov_testkit::scratch::scratch();
    let family = family_on_disk(&scratch);
    assert_eq!(
        family_refusal(&family, "./manifest.toml"),
        "./manifest.toml declares a family of 2 cases; name one with --case, such as --case \
         fam_probe_one"
    );
}

#[test]
fn a_relative_manifest_gives_the_entry_its_absolute_directory_under_the_base() {
    let scratch = cellgov_testkit::scratch::scratch();
    let manifest_path = package_on_disk(&scratch);
    let manifest = manifest::load_console(&manifest_path).expect("manifest");
    let relative = Path::new("spu").join("spu_fixed_value").join(MANIFEST_FILE);
    let entry = manifest_entry_from(&relative, &scratch, &manifest).expect("entry");
    assert_eq!(
        entry.dir,
        std::path::absolute(scratch.join("spu").join("spu_fixed_value")).expect("absolute")
    );
    assert!(entry.dir.is_absolute(), "{}", entry.dir.display());
    assert_eq!(entry.id, "spu_fixed_value");
}
