//! `run` and `fetch` check the deployed test: every case of a family
//! shares one game directory, so both verbs refuse a case that is not
//! the deployed one before they start. Cleanup removes the record
//! before the package it names.

use super::family_case::{family_on_disk, CASE};
use super::*;
use crate::memory_console::{refused, MemoryConsole};
use crate::run::{self, ConsoleOps, Target, DEPLOYED_TEST_FILE};
use crate::transcript::Transcript;
use crate::transport::TransportError;

/// The family case the tests deploy before they name [`CASE`].
const OTHER: &str = "fam_probe_one";

/// The family's one game directory.
const GAME_DIR: &str = "/dev_hdd0/game/CGOV00001";

fn case_verb(bench: &mut Bench, verb: &str, case: &str) -> Result<Report, Box<Failure>> {
    let frame = bench.scratch.join("frame.bin").display().to_string();
    let mut words = vec![verb];
    words.extend(OPERATOR);
    words.extend(["--case", case]);
    if verb == "fetch" {
        words.extend(["--out", frame.as_str()]);
    }
    bench.execute(&words)
}

fn started(bench: &Bench) -> bool {
    bench
        .console
        .calls
        .iter()
        .any(|call| call.starts_with("GET /play.ps3"))
}

#[test]
fn a_run_or_fetch_of_one_case_over_the_deploy_of_another_is_refused_naming_both() {
    for verb in ["run", "fetch"] {
        let mut bench = Bench::new();
        family_on_disk(&bench.scratch);
        case_verb(&mut bench, "deploy", OTHER).expect("deploy");
        let failure = case_verb(&mut bench, verb, CASE).expect_err("another case is deployed");
        match &failure.error {
            RunnerPs3Error::TestNotDeployed {
                game_dir,
                named,
                deployed,
                clear_with,
            } => {
                assert_eq!(game_dir, GAME_DIR, "{verb}");
                assert_eq!(named, CASE, "{verb}");
                assert_eq!(deployed.as_deref(), Some(OTHER), "{verb}");
                assert_eq!(
                    clear_with,
                    &format!(
                        "cellgov ps3 cleanup --host 192.0.2.2 --profile fixture-cex --model \
                         CECH-2001A --cfw \"EvilNAT 4.93 PEX\" --debugger none --case {CASE}, \
                         then cellgov ps3 deploy --host 192.0.2.2 --profile fixture-cex --model \
                         CECH-2001A --cfw \"EvilNAT 4.93 PEX\" --debugger none --case {CASE}"
                    ),
                    "{verb}"
                );
                assert_eq!(
                    failure.error.to_string(),
                    format!(
                        "refused: {GAME_DIR} holds the deploy of {OTHER}, not {CASE}; clear it \
                         with `{clear_with}`"
                    ),
                    "{verb}"
                );
            }
            other => panic!("{verb}: {other:?}"),
        }
        assert_eq!(failure.error.exit_code(), ExitCode::Refused, "{verb}");
        assert!(!started(&bench), "{verb} started a title");
        assert_eq!(
            bench.console.files[&format!("{GAME_DIR}/USRDIR/EBOOT.BIN")],
            b"EBOOT of fam_probe_one",
            "{verb} left the deploy as it was"
        );
    }
}

#[test]
fn a_run_over_a_game_directory_that_names_no_test_is_refused() {
    let mut bench = Bench::new();
    family_on_disk(&bench.scratch);
    case_verb(&mut bench, "deploy", CASE).expect("deploy");
    bench
        .console
        .files
        .remove(&format!("{GAME_DIR}/{DEPLOYED_TEST_FILE}"))
        .expect("the deploy wrote the record");
    let failure = case_verb(&mut bench, "run", CASE).expect_err("no record");
    match &failure.error {
        RunnerPs3Error::TestNotDeployed {
            named, deployed, ..
        } => {
            assert_eq!(named, CASE);
            assert_eq!(deployed, &None);
        }
        other => panic!("{other:?}"),
    }
    assert!(!started(&bench), "the run started a title");
}

#[test]
fn a_deployed_case_runs_and_fetches_by_its_own_id() {
    let mut bench = Bench::new();
    family_on_disk(&bench.scratch);
    bench.console.on_start = Some((
        "/dev_hdd0/tmp/cgov_fam_probe_two.bin".to_string(),
        PACKAGED_FRAME.to_vec(),
    ));
    case_verb(&mut bench, "deploy", CASE).expect("deploy");
    assert_eq!(
        bench.console.files[&format!("{GAME_DIR}/{DEPLOYED_TEST_FILE}")],
        CASE.as_bytes()
    );
    case_verb(&mut bench, "run", CASE).expect("run");
    assert!(started(&bench));
    case_verb(&mut bench, "fetch", CASE).expect("fetch");
    assert_eq!(
        std::fs::read(bench.scratch.join("frame.bin")).expect("fetched"),
        PACKAGED_FRAME
    );
    case_verb(&mut bench, "cleanup", CASE).expect("cleanup");
    assert!(
        !bench.console.dirs.contains(GAME_DIR),
        "cleanup removed the game directory and its record"
    );
}

#[test]
fn a_run_over_an_empty_record_names_no_deployed_test() {
    let mut bench = Bench::new();
    family_on_disk(&bench.scratch);
    case_verb(&mut bench, "deploy", CASE).expect("deploy");
    // A store that created the record and then failed leaves it empty.
    bench
        .console
        .files
        .insert(format!("{GAME_DIR}/{DEPLOYED_TEST_FILE}"), Vec::new());
    let failure = case_verb(&mut bench, "run", CASE).expect_err("an empty record");
    match &failure.error {
        RunnerPs3Error::TestNotDeployed {
            deployed,
            clear_with,
            ..
        } => {
            assert_eq!(deployed, &None);
            assert_eq!(
                failure.error.to_string(),
                format!(
                    "refused: {GAME_DIR} holds no record of a deployed test, not {CASE}; clear \
                     it with `{clear_with}`"
                )
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(!started(&bench), "the run started a title");
}

/// A console that lists a directory in the reverse of the in-memory
/// order, so the record lists after `USRDIR` and `PARAM.SFO`, and whose
/// connection drops at the delete of the EBOOT: that delete and every
/// later delete or directory removal fails.
struct DropsAtTheEboot {
    inner: MemoryConsole,
    dropped: bool,
}

impl ConsoleOps for DropsAtTheEboot {
    fn http_status(&mut self, p: &str, t: &mut Transcript) -> Result<u16, TransportError> {
        self.inner.http_status(p, t)
    }
    fn fetch(&mut self, p: &str, t: &mut Transcript) -> Result<Option<Vec<u8>>, TransportError> {
        self.inner.fetch(p, t)
    }
    fn make_dir(&mut self, p: &str, t: &mut Transcript) -> Result<(), TransportError> {
        self.inner.make_dir(p, t)
    }
    fn store(&mut self, p: &str, b: &[u8], t: &mut Transcript) -> Result<(), TransportError> {
        self.inner.store(p, b, t)
    }
    fn list(&mut self, d: &str, t: &mut Transcript) -> Result<Vec<String>, TransportError> {
        let mut names = self.inner.list(d, t)?;
        names.reverse();
        Ok(names)
    }
    fn delete(&mut self, p: &str, t: &mut Transcript) -> Result<(), TransportError> {
        if self.dropped || p.ends_with("/USRDIR/EBOOT.BIN") {
            self.dropped = true;
            return Err(refused(p));
        }
        self.inner.delete(p, t)
    }
    fn remove_dir(&mut self, p: &str, t: &mut Transcript) -> Result<(), TransportError> {
        if self.dropped {
            return Err(refused(p));
        }
        self.inner.remove_dir(p, t)
    }
}

#[test]
fn a_cleanup_that_stops_part_way_removes_the_record_before_the_package() {
    let target = Target::new("CGOV00001", "cgov_fam_probe_two.bin");
    let mut inner = MemoryConsole::with_package(&target);
    inner
        .files
        .insert(target.deployed_test_path(), CASE.as_bytes().to_vec());
    let mut console = DropsAtTheEboot {
        inner,
        dropped: false,
    };
    let error = run::cleanup(&mut console, &target, &mut Transcript::new())
        .expect_err("the connection dropped");
    assert!(matches!(error, RunnerPs3Error::Cleanup { .. }), "{error:?}");
    assert!(
        console
            .inner
            .files
            .contains_key(&format!("{}/EBOOT.BIN", target.usrdir)),
        "the package stays in part"
    );
    assert!(
        !console
            .inner
            .files
            .contains_key(&target.deployed_test_path()),
        "the record went first"
    );
    match run::require_deployed(&mut console, &target, CASE, "clear", &mut Transcript::new()) {
        Err(RunnerPs3Error::TestNotDeployed { deployed, .. }) => assert_eq!(deployed, None),
        other => panic!("a partial package runs: {other:?}"),
    }
}
