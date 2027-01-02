use super::*;
use cellgov_testkit::scratch::{scratch_labeled, ScratchDir};

fn refused() -> RenameRefused {
    RenameRefused {
        attempts: 1,
        source: std::io::Error::other("refused"),
    }
}

/// Three files that hold `old` and a change of each to `new`.
fn three_files() -> (ScratchDir, Vec<PathBuf>) {
    let dir = scratch_labeled("replace_files");
    let paths: Vec<PathBuf> = ["a.tsv", "b.tsv", "c.tsv"]
        .iter()
        .map(|name| dir.join(name))
        .collect();
    for path in &paths {
        fs::write(path, "old\n").unwrap();
    }
    (dir, paths)
}

fn changes(paths: &[PathBuf]) -> Vec<FileChange<'static>> {
    paths
        .iter()
        .map(|path| FileChange {
            path: path.clone(),
            old: "old\n",
            new: "new\n",
        })
        .collect()
}

fn texts(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect()
}

/// Replaces the files with a rename that refuses the calls whose 1-based numbers are in `refusals`.
fn replace_with(paths: &[PathBuf], refusals: &[usize]) -> Result<(), ReplaceFilesError> {
    let mut call = 0;
    replace_files_with(&changes(paths), |from, to| {
        call += 1;
        if refusals.contains(&call) {
            return Err(refused());
        }
        rename_with_retry(from, to).map(|_| ())
    })
}

#[test]
fn a_refused_rename_restores_every_file_or_names_the_changed_ones() {
    // Calls 1 to 3 replace the files. A refusal of call 3 leaves calls 4 and 5 to restore a and b.
    for (refusals, expected, changed) in [
        (&[][..], ["new\n", "new\n", "new\n"], None),
        (&[1], ["old\n", "old\n", "old\n"], Some(vec![])),
        (&[3], ["old\n", "old\n", "old\n"], Some(vec![])),
        (&[3, 4], ["new\n", "old\n", "old\n"], Some(vec![0])),
        (&[3, 4, 5], ["new\n", "new\n", "old\n"], Some(vec![0, 1])),
    ] {
        let (dir, paths) = three_files();
        let outcome = replace_with(&paths, refusals);
        assert_eq!(texts(&paths), expected, "{refusals:?}");
        let kept = changed.map(|kept| {
            kept.into_iter()
                .map(|index: usize| paths[index].clone())
                .collect::<Vec<_>>()
        });
        match (outcome, kept) {
            (Ok(()), None) => {}
            (Err(ReplaceFilesError::Refused { .. }), Some(kept)) if kept.is_empty() => {}
            (Err(ReplaceFilesError::Torn { changed, .. }), Some(kept)) => {
                assert_eq!(changed, kept, "{refusals:?}");
            }
            (outcome, kept) => panic!("{refusals:?}: {outcome:?}, expected {kept:?}"),
        }
        assert_eq!(
            fs::read_dir(&*dir).unwrap().count(),
            3,
            "{refusals:?}: a staged file stays"
        );
    }
}

#[test]
fn a_renamed_file_gets_the_time_after_its_rename() {
    // A refusal of call 3 puts the old text back in a and b.
    for refusal in [None, Some(3)] {
        let (_dir, paths) = three_files();
        let mut call = 0;
        let outcome = replace_files_with(&changes(&paths), |from, to| {
            call += 1;
            if refusal == Some(call) {
                return Err(refused());
            }
            // An old time stands for a rename that waits long after the staging.
            let staged = File::options().write(true).open(from).unwrap();
            staged.set_modified(SystemTime::UNIX_EPOCH).unwrap();
            drop(staged);
            rename_with_retry(from, to).map(|_| ())
        });
        assert_eq!(outcome.is_ok(), refusal.is_none(), "{outcome:?}");
        for path in &paths {
            let time = fs::metadata(path).unwrap().modified().unwrap();
            assert!(time > SystemTime::UNIX_EPOCH, "{refusal:?}: {path:?}");
        }
    }
}

#[test]
fn a_file_that_cannot_be_staged_changes_no_file() {
    let (dir, mut paths) = three_files();
    let present = paths.clone();
    paths.push(dir.join("absent/d.tsv"));
    let outcome = replace_with(&paths, &[]);
    assert!(
        matches!(&outcome, Err(ReplaceFilesError::Stage { path, .. }) if *path == paths[3]),
        "{outcome:?}"
    );
    assert_eq!(texts(&present), ["old\n"; 3]);
    assert_eq!(fs::read_dir(&*dir).unwrap().count(), 3);
}
