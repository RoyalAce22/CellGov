//! Fixture access and the gate checks that the PPU reference-set test
//! files share.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::capture::{file_name, reference_has_captures, render};
use crate::ppu_reference::{
    parse_reference_file, replay_reference, PpuReferenceFile, PpuReferenceSet, PpuReferenceVector,
    ReferenceField,
};
use cellgov_testkit::regenerate::write_if_asked;

/// A named change to a vector's expected end, which the replay must then
/// refuse.
pub(super) type Change = (&'static str, fn(&mut PpuReferenceVector));

/// The directory that holds the committed reference files.
pub(super) fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ppu_reference")
}

/// The committed set in the reference file `file`.
pub(super) fn committed(file: &str) -> PpuReferenceSet {
    let path = fixtures().join(file);
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match parse_reference_file(&json).unwrap_or_else(|e| panic!("{}: {e}", path.display())) {
        PpuReferenceFile::Set(set) => set,
        PpuReferenceFile::Single(_) => panic!("{}: a single-vector file", path.display()),
    }
}

/// The committed set of the instruction unit `unit`.
pub(super) fn committed_set(unit: &str) -> PpuReferenceSet {
    committed(&file_name(unit))
}

/// Asserts that each committed file equals the set that `sets` builds
/// for it, and writes the set instead when the regenerate mode is on.
///
/// The check fails when no probe has a capture. The failure message
/// lists every stale path.
pub(super) fn assert_files_current<I>(sets: impl FnOnce() -> I)
where
    I: IntoIterator<Item = (String, PpuReferenceSet)>,
{
    assert!(
        reference_has_captures(),
        "no PPU probe has a capture under the reference profile"
    );
    let mut stale = Vec::new();
    for (name, set) in sets() {
        let want = render(&set);
        let path = fixtures().join(&name);
        if write_if_asked(&path, &want) {
            continue;
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        if have.replace("\r\n", "\n") != want {
            stale.push(path.display().to_string());
        }
    }
    assert!(
        stale.is_empty(),
        "stale; rerun with CELLGOV_REGENERATE=1:\n{}",
        stale.join("\n")
    );
}

/// Returns `(name, set)` and asserts that the set has a vector.
pub(super) fn captured(name: String, set: PpuReferenceSet) -> (String, PpuReferenceSet) {
    assert!(!set.vectors.is_empty(), "{name}: no captured case");
    (name, set)
}

/// The features in `required` that no vector of `set` shows.
pub(super) fn missing<F, S>(
    required: BTreeSet<String>,
    set: &PpuReferenceSet,
    shown: F,
) -> Vec<String>
where
    F: Fn(&PpuReferenceVector) -> S,
    S: IntoIterator<Item = String>,
{
    let have: BTreeSet<String> = set.vectors.iter().flat_map(shown).collect();
    required.difference(&have).cloned().collect()
}

/// Asserts that `missing` finds no missing feature for any of `units`.
///
/// The failure message names each short unit and its missing features.
pub(super) fn assert_floor<'a>(
    units: impl IntoIterator<Item = &'a str>,
    missing: impl Fn(&str) -> Vec<String>,
) {
    let mut checked = 0;
    let short: Vec<String> = units
        .into_iter()
        .filter_map(|unit| {
            checked += 1;
            let missing = missing(unit);
            (!missing.is_empty()).then(|| format!("{unit}: {missing:?}"))
        })
        .collect();
    assert!(checked > 0, "gate went vacuous: no unit was checked");
    assert!(short.is_empty(), "{}", short.join("\n"));
}

/// Asserts that `pending.txt` lists no instruction of `units`.
pub(super) fn assert_pending_lacks<'a>(units: impl IntoIterator<Item = &'a str>) {
    let pending =
        std::fs::read_to_string(fixtures().join("pending.txt")).expect("pending.txt reads");
    let listed: BTreeSet<&str> = pending.lines().map(str::trim).collect();
    let mut checked = 0;
    for unit in units {
        checked += 1;
        assert!(
            !listed.contains(format!("instruction:{unit}").as_str()),
            "{unit} is still pending"
        );
    }
    assert!(checked > 0, "gate went vacuous: no unit was checked");
}

/// Asserts that `vector` replays to a match, and that each change of
/// `changes`, made alone to a copy, makes the replay refuse it.
pub(super) fn assert_changes_fail(name: &str, vector: &PpuReferenceVector, changes: &[Change]) {
    assert!(!changes.is_empty(), "{name}: no change to make");
    assert!(
        replay_reference(&vector.to_artifact())
            .expect("replays")
            .is_match(),
        "{name}: the unchanged vector does not match"
    );
    for (what, change) in changes {
        let mut changed = vector.clone();
        change(&mut changed);
        let replay = replay_reference(&changed.to_artifact()).expect("replays");
        assert!(
            !replay.is_match(),
            "{name}: the changed {what} still matches"
        );
    }
}

/// Asserts [`assert_changes_fail`] for the first vector of each
/// committed file in `files`.
pub(super) fn assert_one_bit_change_fails(
    files: impl IntoIterator<Item = String>,
    changes: &[Change],
) {
    let mut checked = 0;
    for file in files {
        checked += 1;
        let set = committed(&file);
        assert_changes_fail(&file, &set.vectors[0], changes);
    }
    assert!(checked > 0, "gate went vacuous: no file was checked");
}

/// The last hex digit of the expected VR 3 changed.
pub(super) const VR: Change = ("VR", |v| {
    let ReferenceField::Value { value } = &mut v.expected.state.vr_hex else {
        panic!("the expected VRs are a value");
    };
    let vr = &mut value[3];
    let last = vr.pop().expect("a hex digit");
    vr.push(if last == '0' { '1' } else { '0' });
});

/// The low bit of the expected VSCR flipped.
pub(super) const VSCR: Change = ("VSCR", |v| {
    let ReferenceField::Value { value } = &mut v.expected.state.vscr else {
        panic!("the expected VSCR is a value");
    };
    *value ^= 1;
});
