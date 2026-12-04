//! The assertion that a microtest's CellGov run meets its reference,
//! over [`check_microtest_reference`].

use std::path::Path;

use cellgov_compare::reference_check::check_microtest_reference;
use cellgov_compare::Observation;

/// Assert that `cellgov` matches the reference of microtest `name` in
/// memory. The failure names the reference that the run was held to.
#[track_caller]
pub(crate) fn assert_matches_reference(name: &str, cellgov: &Observation) {
    let suite = cellgov_micro_suite::micro_suite!();
    let dir = suite
        .test_dir(name)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/scenario_observations");
    if let Err(e) =
        check_microtest_reference(name, &dir, &suite.profiles_path(), &scenarios, cellgov)
    {
        panic!("{e}");
    }
}
