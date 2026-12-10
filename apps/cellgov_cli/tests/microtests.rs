//! Boots every bootable microtest under `tests/micro/` and
//! checks the `CGOV` payload it reports against the values its design
//! fixes.
//!
//! Compiled only under the `microtests` feature: the ELFs are
//! gitignored build output, so opting in declares the microtest tree built and
//! a missing artifact is a hard error rather than a skip. Build each
//! with `tests/micro/<subsystem>/<name>/build.sh` in a ps3dev+PSL1GHT toolchain
//! image -- requirements are in each script's header.
//!
//! Every expectation below is derived from the microtest's own
//! documented output layout (a sum is `N*(N-1)/2` for that test's
//! `MESSAGES`, a counter is `2 * INCREMENTS_PER_THREAD`), never copied
//! from a previous run's output. A table transcribed from observed
//! bytes would re-pass whatever the code currently does, which is the
//! failure this gate exists to catch.

#![allow(
    clippy::print_stderr,
    reason = "integration test harness: stderr carries per-case verdicts and diagnostics"
)]
#![allow(
    clippy::unwrap_used,
    reason = "integration test: .unwrap() panics on unexpected failure are the right behavior"
)]

use cellgov_testkit::paths::workspace_root;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use cellgov_compare::{Observation, ObservedOutcome};

#[path = "common/boot_slots.rs"]
mod boot_slots;
use boot_slots::BootSlots;

#[path = "microtests/cases.rs"]
mod cases;
use cases::{Case, Exact, NonZero, CASES};

/// Env override for how many microtest boots run at once (floor 1).
const OVERRIDE_ENV: &str = "CELLGOV_MICROTESTS_MAX_CONCURRENT";

/// Memory budget per microtest boot: one commits about 2.2 GiB, nearly
/// all of it guest regions it never touches.
const PER_SLOT_BYTES: u64 = 5 * 512 * 1024 * 1024;

/// The boot slots every walk in this binary shares, so walks that run
/// as threads of one process stay inside one memory budget.
fn boot_slots() -> &'static BootSlots {
    static SLOTS: OnceLock<BootSlots> = OnceLock::new();
    SLOTS.get_or_init(|| BootSlots::new(OVERRIDE_ENV, PER_SLOT_BYTES))
}

/// Boot each case once per run id, as many at a time as
/// [`boot_slots`] allows.
///
/// The result holds one row per case, in the order of `cases`, and each
/// row holds one observation per run id, in the order of `run_ids`.
///
/// # Panics
///
/// When a boot does: [`run_observation`]'s panic prints from the worker,
/// and the walk then fails.
fn boot_each(cases: &[&'static Case], run_ids: &[&str]) -> Vec<Vec<Observation>> {
    let runs: Vec<Run<'_>> = run_ids
        .iter()
        .map(|&id| Run {
            id,
            args: &[],
            state_trace: false,
        })
        .collect();
    boot_runs(cases, &runs)
        .into_iter()
        .map(|row| row.into_iter().map(|boot| boot.observation).collect())
        .collect()
}

/// One boot of a case: the run id that names its scratch directory, the
/// `boot run` flags it adds, and whether it saves a state trace.
#[derive(Debug, Clone, Copy)]
struct Run<'a> {
    id: &'a str,
    args: &'a [&'a str],
    state_trace: bool,
}

/// What one boot left: its observation, and the state trace file when
/// the run saved one.
struct Boot {
    observation: Observation,
    state_trace: Option<PathBuf>,
}

/// Boot each case once per run, as many at a time as [`boot_slots`]
/// allows.
///
/// The result holds one row per case, in the order of `cases`, and each
/// row holds one boot per run, in the order of `runs`.
///
/// # Panics
///
/// When a boot does: [`run_observation`]'s panic prints from the worker,
/// and the walk then fails.
fn boot_runs(cases: &[&'static Case], runs: &[Run<'_>]) -> Vec<Vec<Boot>> {
    boot_runs_then(cases, runs, |_, row| row)
}

/// Boot each case once per run as [`boot_runs`] does, and pass each
/// case's row to `finish` once its last boot ends.
///
/// - The boots start in descending order of the case's step cap, so
///   the long runs that the table gives a larger cap do not end the
///   walk alone.
/// - The worker that ends a case's last boot frees its slot and then
///   runs `finish`, so `finish` overlaps the other cases' boots.
///
/// The result holds one `finish` value per case, in the order of
/// `cases`.
///
/// # Panics
///
/// When a boot or `finish` does: the panic prints from the worker, and
/// the walk then fails.
fn boot_runs_then<T: Send>(
    cases: &[&'static Case],
    runs: &[Run<'_>],
    finish: impl Fn(&'static Case, Vec<Boot>) -> T + Sync,
) -> Vec<T> {
    let jobs: Vec<(usize, usize)> = (0..cases.len())
        .flat_map(|c| (0..runs.len()).map(move |r| (c, r)))
        .collect();
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(cases[jobs[i].0].max_steps));
    let boots: Vec<Mutex<Option<Boot>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
    let pending: Vec<AtomicUsize> = cases.iter().map(|_| AtomicUsize::new(runs.len())).collect();
    let finished: Vec<Mutex<Option<T>>> = cases.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let workers = boot_slots().limit().min(jobs.len()).max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(&i) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (c, r) = jobs[i];
                    let boot = {
                        let _slot = boot_slots().acquire();
                        run_observation(cases[c], runs[r])
                    };
                    *boots[i].lock().expect("boot slot poisoned") = Some(boot);
                    if pending[c].fetch_sub(1, Ordering::AcqRel) != 1 {
                        continue;
                    }
                    let row: Vec<Boot> = boots[c * runs.len()..(c + 1) * runs.len()]
                        .iter()
                        .map(|slot| {
                            slot.lock()
                                .expect("boot slot poisoned")
                                .take()
                                .expect("every boot of the case ran")
                        })
                        .collect();
                    let value = finish(cases[c], row);
                    *finished[c].lock().expect("finish slot poisoned") = Some(value);
                }
            });
        }
    });
    finished
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .expect("finish slot poisoned")
                .expect("every case finished")
        })
        .collect()
}

/// Microtests that import firmware libraries (libgcm, for the RSX ones),
/// and the firmware they boot against. Their boot loads the firmware's
/// modules from the store under `vfs/`, so they boot only under the
/// `installed-firmware-tests` feature, which declares that firmware
/// installed; see [`boots_here`].
const FIRMWARE_CASES: &[&str] = &[
    "rsx_flip_status_transition",
    "rsx_label_write_poll",
    "rsx_semaphore_post",
];

/// The firmware a [`FIRMWARE_CASES`] microtest boots against: the
/// reference console's.
const FIRMWARE: &str = "4.93";

/// Microtests that read the operator's key vault under `vfs/` and boot
/// no firmware: `process_spawn_wait` spawns an SCE-wrapped
/// `child.self`. An installed firmware implies the vault, so these boot
/// under `installed-firmware-tests` too.
const KEY_VAULT_CASES: &[&str] = &["process_spawn_wait"];

/// Does this build boot the case `name`? Every case but a
/// [`FIRMWARE_CASES`] or [`KEY_VAULT_CASES`] one, and those too under
/// `installed-firmware-tests`.
fn boots_here(name: &str) -> bool {
    cfg!(feature = "installed-firmware-tests")
        || !(FIRMWARE_CASES.contains(&name) || KEY_VAULT_CASES.contains(&name))
}

/// The cases this build boots, in table order.
fn booted_cases() -> impl Iterator<Item = &'static Case> {
    CASES.iter().filter(|case| boots_here(case.name))
}

/// Microtests CellGov runs wrong, each with the open tracker issue that
/// owns the defect. Such a case must still fail its payload check and
/// still differ from its console capture: once it passes, the suite
/// fails until the entry goes, so a fixed defect cannot hide here.
const KNOWN_DEFECTS: &[(&str, u32)] = &[
    ("lv2_event_flag_answers", 3888),
    ("lv2_event_flag_wake_order", 3888),
    ("lv2_process_object_counts", 3892),
    ("lv2_semaphore_refusals_wakes", 3896),
];

/// The issue that owns `name`'s known defect, if it has one.
fn known_defect(name: &str) -> Option<u32> {
    KNOWN_DEFECTS
        .iter()
        .find(|(case, _)| *case == name)
        .map(|(_, issue)| *issue)
}

fn manifest_path(name: &str) -> PathBuf {
    cellgov_micro_suite::microtest_dir!(name).join("manifest.toml")
}

/// Boot one microtest as `run` says and return what the boot left.
///
/// The run id gives each re-run of one case its own scratch directory,
/// so the determinism pass cannot race the payload pass on one file.
fn run_observation(case: &Case, run: Run<'_>) -> Boot {
    let manifest = manifest_path(case.name);
    assert!(
        manifest.is_file(),
        "{}: manifest missing at {}",
        case.name,
        manifest.display()
    );

    let scratch = workspace_root()
        .join("target")
        .join("microtests_scratch")
        .join(std::process::id().to_string())
        .join(case.name)
        .join(run.id);
    std::fs::create_dir_all(&scratch).expect("create scratch");
    let observation_path = scratch.join("observation.json");
    std::fs::remove_file(&observation_path).ok();
    let state_trace = run.state_trace.then(|| scratch.join("state.trace"));

    let mut boot = Command::new(env!("CARGO_BIN_EXE_cellgov"));
    boot.args(["boot", "run"])
        .arg("--title-manifest")
        .arg(&manifest)
        .arg("--max-steps")
        .arg(case.max_steps.to_string())
        .arg("--save-observation")
        .arg(&observation_path)
        .args(run.args)
        .current_dir(workspace_root());
    if let Some(path) = &state_trace {
        boot.arg("--save-state-trace").arg(path);
    }
    if FIRMWARE_CASES.contains(&case.name) {
        assert!(
            boots_here(case.name),
            "{} boots against firmware {FIRMWARE}; run it with --features installed-firmware-tests",
            case.name
        );
        boot.args(["--fw", FIRMWARE]);
    } else {
        // The rest are freestanding PSL1GHT binaries that bind no
        // firmware namespace. Suppressing auto-discovery keeps the
        // verdict the same on a machine that happens to have firmware
        // installed.
        boot.env("CELLGOV_NO_FIRMWARE_DIR", "1");
    }
    let output = boot.output().expect("spawn cellgov boot run");

    // A known defect's run may end unsuccessfully (MAX_STEPS); its
    // observation still carries the outcome the checks hold it to.
    let tolerated = known_defect(case.name).is_some() && observation_path.is_file();
    if !output.status.success() && !tolerated {
        eprintln!(
            "--- stdout ---\n{}",
            String::from_utf8_lossy(&output.stdout)
        );
        eprintln!(
            "--- stderr ---\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        panic!("{}: cellgov boot run exited non-zero", case.name);
    }

    // Every microtest writes its CGOV length word from a stack buffer;
    // a dropped capture means the driver refused a mapped address.
    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(line) = stdout
        .lines()
        .find(|l| l.starts_with("tty_oob_captures_dropped:"))
    {
        panic!("{}: boot run dropped TTY captures: {line}", case.name);
    }

    let json = std::fs::read_to_string(&observation_path).unwrap_or_else(|e| {
        panic!(
            "{}: read {}: {e}\nthe microtests feature declares the microtest tree built; \
             build it with the build.sh of {}",
            case.name,
            observation_path.display(),
            case.name,
        )
    });
    Boot {
        observation: serde_json::from_str(&json).expect("deserialize Observation"),
        state_trace,
    }
}

/// The `u32` words of the guest's `CGOV` frame.
///
/// The frame is 4 magic bytes, a big-endian `u32` length, then that
/// many payload bytes. It is located by scanning rather than read at
/// offset 0: the RSX microtests emit a human-readable PASS/FAIL line
/// ahead of the struct.
fn cgov_words(case: &Case, tty: &[u8]) -> Vec<u32> {
    let start = tty
        .windows(4)
        .position(|w| w == b"CGOV")
        .unwrap_or_else(|| {
            panic!(
                "{}: no CGOV frame in {} bytes of TTY: {:?}",
                case.name,
                tty.len(),
                String::from_utf8_lossy(&tty[..tty.len().min(120)]),
            )
        });
    let len_at = start + 4;
    let body_at = len_at + 4;
    assert!(
        body_at <= tty.len(),
        "{}: CGOV frame truncated before its length field",
        case.name
    );
    let len = u32::from_be_bytes(tty[len_at..body_at].try_into().unwrap()) as usize;
    assert!(
        body_at + len <= tty.len(),
        "{}: CGOV frame declares {len} payload bytes but only {} follow",
        case.name,
        tty.len() - body_at,
    );
    assert!(
        len.is_multiple_of(4),
        "{}: CGOV payload {len} bytes is not a whole number of u32 words",
        case.name
    );
    tty[body_at..body_at + len]
        .chunks_exact(4)
        .map(|c| u32::from_be_bytes(c.try_into().unwrap()))
        .collect()
}

/// Check one case's payload, returning a description of each mismatch.
fn check_payload(case: &Case, observation: &Observation) -> Vec<String> {
    let mut problems = Vec::new();
    let words = cgov_words(case, &observation.tty_log);
    if words.len() != case.fields.len() {
        problems.push(format!(
            "payload is {} words, table expects {} ({})",
            words.len(),
            case.fields.len(),
            case.fields
                .iter()
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join(", "),
        ));
        return problems;
    }
    for (&word, &(field, expect)) in words.iter().zip(case.fields) {
        match expect {
            Exact(want) if word != want => {
                problems.push(format!("{field}: expected 0x{want:08x}, got 0x{word:08x}"))
            }
            NonZero if word == 0 => {
                problems.push(format!("{field}: expected non-zero, got 0"));
            }
            _ => {}
        }
    }
    problems
}

/// A run that did not reach `sys_process_exit` leaves a truncated or
/// absent payload, so the outcome has to settle before any field is
/// read.
fn check_outcome(case: &Case, observation: &Observation) -> Option<String> {
    match observation.outcome {
        ObservedOutcome::Completed | ObservedOutcome::ProcessExit => None,
        other => Some(format!(
            "outcome={other:?} (expected ProcessExit); steps={:?}, max_steps={}",
            observation.metadata.steps, case.max_steps,
        )),
    }
}

/// Does this manifest declare a title `boot run` can boot?
///
/// Mirrors `TitleManifest::load_from_text`'s layout acceptance: a
/// `title` table under `[cellgov]`, or -- when the file carries no
/// `cellgov` key at all -- one at the root. The decision is taken off
/// the parsed document rather than off line text: a scan for the
/// literal `[cellgov.title]` misses the root-level layout and a spaced
/// `[ cellgov.title ]` header alike, and `[cellgov]` alone is the
/// compare-harness scenario shape, not a title.
///
/// `cellgov_cli` has no library target, so an integration test cannot
/// link the loader and this restates its rule.
///
/// # Panics
///
/// On a manifest that does not parse: silently classifying it as
/// non-bootable is the same hole under a different cause.
fn declares_a_cellgov_title(path: &std::path::Path, text: &str) -> bool {
    let doc: toml::Table = text
        .parse()
        .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
    match doc.get("cellgov") {
        Some(nested) => nested.get("title").is_some(),
        None => doc.get("title").is_some(),
    }
}

#[path = "microtests/microtests_tests.rs"]
mod tests;

#[path = "microtests/hardware_match_tests.rs"]
mod hardware_match_tests;

#[path = "microtests/capture_gaps.rs"]
mod capture_gaps;

#[path = "microtests/expectation_authority_tests.rs"]
mod expectation_authority_tests;

#[path = "microtests/neutrality_tests.rs"]
mod neutrality_tests;

#[path = "microtests/family_elf_tests.rs"]
mod family_elf_tests;
