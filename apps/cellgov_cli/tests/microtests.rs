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

/// A microtest CellGov runs wrong: the payload words it may get wrong,
/// grouped by the open tracker issue that owns each word.
struct KnownDefect {
    case: &'static str,
    /// `(issue, word indices)` pairs, sorted by issue. A word index
    /// counts `u32` words from the start of the payload.
    words: &'static [(u32, &'static [usize])],
}

/// Microtests CellGov runs wrong, and the payload words each may get
/// wrong. The payload check and the capture check fail on any other
/// wrong word of the case, and on a listed word that is now right.
/// A fix drops its words from the lists, and a case with no word left
/// leaves the table.
const KNOWN_DEFECTS: &[KnownDefect] = &[
    KnownDefect {
        case: "lv2_event_flag_answers",
        words: &[(3888, &[68, 76, 77, 78, 88, 94, 100])],
    },
    KnownDefect {
        case: "lv2_event_flag_wake_order",
        words: &[(
            3888,
            &[
                1, 2, 3, 21, 22, 23, 24, 26, 122, 123, 134, 285, 290, 291, 292, 293,
            ],
        )],
    },
    KnownDefect {
        case: "lv2_process_object_counts",
        words: &[
            // The counts of the five classes the system modules hold.
            (
                3892,
                &[
                    200, 236, 240, 248, 252, 296, 332, 336, 344, 348, 392, 428, 432, 440, 444, 488,
                    524, 528, 536, 540, 584, 620, 624, 632, 636, 680, 716, 720, 728, 732, 776, 812,
                    816, 824, 828, 872, 908, 912, 920, 924, 968, 1004, 1008, 1016, 1020, 1064,
                    1100, 1104, 1112, 1116, 1160, 1196, 1200, 1208, 1212, 1256, 1292, 1296, 1304,
                    1308, 1352, 1388, 1392, 1400, 1404, 1448, 1484, 1488, 1496, 1500, 1544, 1580,
                    1584, 1592, 1596, 1640, 1676, 1680, 1688, 1692, 1736, 1772, 1776, 1784, 1788,
                    1832, 1868, 1872, 1880, 1884, 1928, 1964, 1968, 1976, 1980, 2024, 2060, 2064,
                    2072, 2076, 2120, 2156, 2160, 2168, 2172, 2216, 2252, 2256, 2264, 2268, 2312,
                    2348, 2352, 2360, 2364, 2408, 2444, 2448, 2456, 2460, 2504, 2540, 2544, 2552,
                    2556, 2600, 2636, 2640, 2648, 2652, 2792, 2828, 2832, 2840, 2844,
                ],
            ),
            // The failure record, the open and close answers, and the
            // descriptor counts.
            (
                3893,
                &[
                    1, 2, 3, 18, 19, 45, 424, 520, 616, 712, 808, 904, 1000, 1096, 1192, 1288,
                    1384, 1480, 1576, 1672, 1768, 1864, 1960, 2056, 2152, 2248, 2344, 2440, 2536,
                    2632, 2824,
                ],
            ),
        ],
    },
];

/// The known defect of the case `name`, if the case has one.
fn known_defect(name: &str) -> Option<&'static KnownDefect> {
    KNOWN_DEFECTS.iter().find(|defect| defect.case == name)
}

/// The words of the case `name` that [`KNOWN_DEFECTS`] lists, empty
/// for a case with no known defect.
fn listed_words(name: &str) -> &'static [(u32, &'static [usize])] {
    known_defect(name).map_or(&[], |defect| defect.words)
}

/// One payload word that differs from what a check holds it to.
#[derive(Debug, PartialEq, Eq)]
struct WordMismatch {
    index: usize,
    problem: String,
}

/// The problems of `case` once its `listed` words are allowed.
///
/// - A mismatch at a word that `listed` does not hold is a problem.
/// - A listed word that `checks` says the check judges, and that has
///   no mismatch, is a problem: its entry is stale.
fn unlisted_and_stale(
    case: &Case,
    listed: &[(u32, &[usize])],
    mismatches: &[WordMismatch],
    checks: impl Fn(usize) -> bool,
) -> Vec<String> {
    let mut problems: Vec<String> = mismatches
        .iter()
        .filter(|m| !listed.iter().any(|(_, words)| words.contains(&m.index)))
        .map(|m| format!("word {}: {}", m.index, m.problem))
        .collect();
    for &(issue, words) in listed {
        for &index in words {
            if checks(index) && !mismatches.iter().any(|m| m.index == index) {
                problems.push(format!(
                    "word {index} ({}) is right, so #{issue} no longer reproduces there; \
                     drop {index} from its KNOWN_DEFECTS entry",
                    case.fields[index].0
                ));
            }
        }
    }
    problems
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

    // A known defect's case is held to every word its row does not
    // list, so its run exits as cleanly as any other case's: a non-zero
    // status with a ProcessExit outcome (a lost syscall-wake anomaly)
    // is a failure here too.
    if !output.status.success() {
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

/// The length of a `CGOV` frame's header: the 4 magic bytes and the
/// big-endian `u32` payload length.
const CGOV_HEADER: usize = 8;

/// The `u32` words of the guest's `CGOV` frame.
fn cgov_words(case: &Case, tty: &[u8]) -> Vec<u32> {
    payload_words(&cgov_frame(case, tty)[CGOV_HEADER..])
}

/// The big-endian `u32` words of a whole-word `payload`.
fn payload_words(payload: &[u8]) -> Vec<u32> {
    payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_be_bytes(*c))
        .collect()
}

/// The guest's whole `CGOV` frame in `tty`: the header, then the
/// payload of whole `u32` words that the header states.
///
/// The function scans for the frame instead of reading offset 0: the
/// RSX microtests emit a human-readable PASS/FAIL line ahead of the
/// struct.
fn cgov_frame<'a>(case: &Case, tty: &'a [u8]) -> &'a [u8] {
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
    let body_at = start + CGOV_HEADER;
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
    &tty[start..body_at + len]
}

/// Check one case's payload `words` against the table.
///
/// The result is each word that differs from its expectation, or the
/// error when the payload length is not the table's.
fn check_payload(case: &Case, words: &[u32]) -> Result<Vec<WordMismatch>, String> {
    if words.len() != case.fields.len() {
        return Err(format!(
            "payload is {} words, table expects {} ({})",
            words.len(),
            case.fields.len(),
            case.fields
                .iter()
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    let mut mismatches = Vec::new();
    for (index, (&word, &(field, expect))) in words.iter().zip(case.fields).enumerate() {
        let problem = match expect {
            Exact(want) if word != want => {
                format!("{field}: expected 0x{want:08x}, got 0x{word:08x}")
            }
            NonZero if word == 0 => format!("{field}: expected non-zero, got 0"),
            _ => continue,
        };
        mismatches.push(WordMismatch { index, problem });
    }
    Ok(mismatches)
}

/// Can the payload check see that `case`'s word `index` is right? Only
/// for a word the table pins to one value: a wrong value of a
/// `NonZero` word can be non-zero too.
fn table_pins(case: &Case, index: usize) -> bool {
    matches!(case.fields[index].1, Exact(_))
}

/// The payload check's problems for `case`'s payload `words` once its
/// `listed` words are allowed: the length error, or each unlisted wrong
/// word and each listed word that the table pins and the payload holds
/// right.
fn payload_problems(case: &Case, listed: &[(u32, &[usize])], words: &[u32]) -> Vec<String> {
    match check_payload(case, words) {
        Err(problem) => vec![problem],
        Ok(mismatches) => {
            unlisted_and_stale(case, listed, &mismatches, |index| table_pins(case, index))
        }
    }
}

/// The `u32` words of the console's payload in the capture directory
/// `capture`.
fn console_words(case: &Case, capture: &std::path::Path) -> Vec<u32> {
    let payload = cellgov_micro_suite::frame_payload(&capture.join("cgov_frame.bin"));
    assert!(
        payload.len().is_multiple_of(4),
        "{}: console payload {} bytes is not a whole number of u32 words",
        case.name,
        payload.len()
    );
    payload_words(&payload)
}

/// The payload byte ranges the manifest declares volatile.
fn volatile_payload_ranges(
    m: &cellgov_compare::manifest::ConsoleManifest,
) -> Vec<std::ops::Range<u64>> {
    m.ps3
        .volatile
        .iter()
        .map(|range| {
            let region = m
                .observe
                .memory_regions
                .iter()
                .find(|r| r.name == range.region)
                .unwrap_or_else(|| panic!("volatile range names no region: {}", range.region));
            let start = region.payload_offset() + range.offset;
            start..start + range.size
        })
        .collect()
}

/// Is payload word `index` inside one of the `volatile` byte ranges?
fn word_is_volatile(index: usize, volatile: &[std::ops::Range<u64>]) -> bool {
    let at = 4 * index as u64;
    volatile.iter().any(|r| r.start < at + 4 && at < r.end)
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

#[path = "microtests/capture_identity_tests.rs"]
mod capture_identity_tests;

#[path = "microtests/expectation_authority_tests.rs"]
mod expectation_authority_tests;

#[path = "microtests/known_defects_tests.rs"]
mod known_defects_tests;

#[path = "microtests/neutrality_tests.rs"]
mod neutrality_tests;

#[path = "microtests/family_elf_tests.rs"]
mod family_elf_tests;
