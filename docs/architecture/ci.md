# Continuous integration

**The workflows and the local gates run the same command groups of
`.github/ci.sh`.** A group prints the time of each command and of the
whole group, so a slow or failed run names the command that caused it.
This document gives the facts that a person who changes a workflow or a
gate needs and that are too long for a comment: the budget, the
toolchains, the caches, the failure classes, the local gates and the
measurements.

## Workflows

| Workflow | When it runs | What it checks |
| --- | --- | --- |
| `ci.yml` | Each push to `main`, each pull request to `main`, and by hand | Format, lints and rustdoc; dependencies; the MSRV build; the tests on Linux and Windows; the microtests |
| `decoder-sweep.yml` | Weekly, and by hand | Every PPU word against the decoder, the encoder and the gap tables; every SPU word for a decoder panic |
| `fuzz.yml` | Weekly, and by hand | The full-budget fuzz campaigns, the repeated-trial evaluations, the engine reach tests and the long PPU and SPU sweeps |
| `sweeps.yml` | Weekly, and by hand | Each float operation or SPU instruction over its whole input space |
| `loader-fuzz.yml` | Weekly, and by hand | The `cargo fuzz` targets over the ELF, PRX and SPU image parsers |
| `scheduled-skip.yml` | Called by `decoder-sweep.yml`, `fuzz.yml` and `sweeps.yml` | Whether a scheduled run repeats the last successful one |
| `private/external-data.yml` | In the private repository only: each push to `main`, weekly, and by hand | The external-data tests and the anchor sweep, on a self-hosted Windows runner |

Every workflow has read-only access to the repository contents. No
workflow writes a release, a comment or a commit, so a leaked token can
only read. A finding is an uploaded artifact and a red job.

The continuous build runs a bounded form of each scheduled check: the
fuzz smoke set, the operand classes and a fixed-seed sample of each
sweep, and a stable sample of each loader fuzz property in
`cargo test -p cellgov_fuzz`. The scheduled workflows run the full
spaces and budgets, which a build on each push cannot pay for.

The `deny` job runs `cargo deny` over `Cargo.lock`. In one run, it
checks four things:

- known vulnerabilities, from the RustSec advisory database;
- each dependency's declared license, against the allow list in
  `deny.toml`;
- the sources: it refuses a git or unknown-registry source;
- the dependency shape: no wildcard version, and duplicates reported.

`cargo audit` reads advisories only, so the workflow uses `cargo deny`.

## Budget

Every lint, check and test job of `ci.yml` finishes in 30 minutes. Each
such job has a `timeout-minutes` of 40, a margin above the budget. A
blocking job that passes it stops and ends as `infrastructure` in the
verdict. To raise the budget, change the budget comment in `ci.yml` and
all of those timeouts in one commit.

## Job names and the verdict

The `CI` job is the verdict: the one check that a branch protection rule
requires. Its `needs` lists the blocking jobs and nothing else, so the
result of an informational job, a timeout included, does not change the
verdict.

Every other job name ends in `blocking` or `informational`, and the
config job's `Validate workflow job names` step checks that the suffix
agrees with the `CI` job's `needs`. A name gives its parts in this
order:

1. the job;
2. its toolchain, when it installs one;
3. the runner;
4. the matrix half;
5. the class.

The scheduled workflows have no verdict job, so their job names carry
no class.

## Test legs

The test job runs on Linux and on Windows. The project is developed on
Windows and ships for Windows and Linux. A path, line-ending, console or
file-locking assumption fails only on the platform that it does not
hold on.

Each runner runs two legs, one for each half of `ci.sh test`:

- the debug half: the external-data build check, the debug tests and
  the doctests;
- the release half: the release tests with `cellgov_cli/decrypt`.

The release half is required because `debug_assert!` compiles out in
release, so a `#[should_panic]` test on a debug-only assertion fails
only there. Each half builds every workspace crate cold in its own
profile.
In one job, the two halves in series passed the 40-minute timeout on
Windows.

The command groups of `ci.sh` and where each runs:

| Group | Where it runs |
| --- | --- |
| `check-external-data` | The workspace build check with the external-data features; each debug leg, before its tests; the beta job |
| `test` | Both halves; the beta job |
| `build` | The test builds of both halves with `--no-run`; the beta job, before `test` |
| `build-debug`, `build-release` | The test build of one half; the step before that leg's tests, so a compile error fails a build step |
| `test-debug`, `test-release` | One half each; the debug and the release leg |
| `skipped-debug`, `skipped-release` | The tests that one half skips, with the reason for each from `.github/ignored-tests.txt`; the step after that leg's tests |
| `test-linux` | The tests with no platform dependence; the Linux debug leg |
| `bench-build` | The bench targets with `--no-run`; the Linux debug leg |
| `local` | The pre-push gate only: the release tests without `decrypt`, and the debug tests of the two crates that declare `decrypt` with it on |

Each distinct feature and package selection recompiles the crates whose
features change, so each group runs where it costs least. With `local`,
every pairing of profile and `decrypt` runs before a push.

## Toolchains

Each version has one source, and `ci.sh versions` reads all four:

- the pin: `channel` in `rust-toolchain.toml`;
- the MSRV: `rust-version` of `[workspace.package]` in `Cargo.toml`;
- the nightly: `FUZZ_NIGHTLY` in `.github/ci.env`;
- the microtests toolchain: `MICROTESTS_TOOLCHAIN` in `.github/ci.env`.

A job sets `RUSTUP_TOOLCHAIN`, because `rust-toolchain.toml` outranks
the default that an install step sets. `ci.sh toolchain <name>` then
fails the job unless `rustc` is the toolchain that the job names.

| Job | Toolchain | Reason |
| --- | --- | --- |
| `ci`: config, `CI` | none | They build no Rust. |
| `ci`: lint | pin | It is the only blocking job that denies warnings, so a new lint blocks only when the pin moves. Linux only: format and lint output does not vary by platform. |
| `ci`: lint-stable | stable | It shows a new upstream lint before the pin moves. |
| `ci`: deny | 1.85.0 | This is the Rust of the cargo-deny action's image. cargo-deny compiles nothing, so any toolchain that reads the manifests serves. |
| `ci`: msrv; the pre-push gate's `check` and Linux allocation gate | MSRV | The MSRV promise is that the workspace builds on it. A newer API or language feature fails to compile, and one platform finds that. |
| `ci`: test, microtests; the pre-push gate's microtests image; `fuzz.yml`; `sweeps.yml` | stable | A test result does not depend on the toolchain, and stable is what a user builds with. The image takes the host's stable version, so its tag names a fixed version. |
| `ci`: test-beta | beta | It shows a toolchain regression before it reaches stable. Linux only. |
| `decoder-sweep.yml`; `private/external-data.yml` | pin | A weekly run changes only when the tree does, so a red run names a commit. |
| `loader-fuzz.yml` | nightly | libFuzzer needs a nightly. A dated one makes a toolchain change a commit. |

## Caches

GitHub keeps 10 GB of cache for each repository and evicts the least
recently used entry. When the entries pass 10 GB, they evict one another
and each run builds cold. So the workflows keep few entries, and only a
run on `main` saves one.

A cargo entry holds the third-party dependency artifacts only. A
checkout resets the source modification times, so every workspace crate
rebuilds whatever a cache holds. `Swatinem/rust-cache` drops the
workspace crates, the incremental output and stale files before it
saves, and it sets `CARGO_INCREMENTAL=0`. Its key names the OS, the
toolchain, `Cargo.lock` and every `CARGO*` and `RUST*` environment
variable. A job that restores another job's entry must therefore set
the same values: `fuzz.yml` and `sweeps.yml` set the `ci` workflow's
`CARGO_PROFILE_DEV_DEBUG`, and `MICROTESTS_TOOLCHAIN` names the test
legs' toolchain.

| Entry | Saved by | Restored by |
| --- | --- | --- |
| The lint job's cargo entry | The pinned lint job on `main` | The pinned lint job |
| `test`, one for each OS | The debug test legs on `main` | The debug test legs; the microtests job |
| `test-release`, one for each OS | The release test legs on `main` | The release test legs; `fuzz.yml`; `sweeps.yml` |
| `microtests-<key>` | The microtests job on `main`, when its restore misses | The microtests job |

`shared-key` drops the job name from the key, so another job can restore
an entry. The release half builds the release profile's dependencies,
so it has an entry of its own.

The microtests key is `ci.sh micro-build-key`: a hash of the tracked
build inputs under `tests/micro`, without the console captures and the
suite files. A run that changes no build input builds no microtest.

Five cargo entries are saved. A job that saves none restores the entry
of another job, or has no cache:

- lint-stable: clippy reuses little of the stable test builds, and no
  verdict waits on it;
- msrv: no saved entry is keyed to the MSRV, and the cold check ends
  before the test legs;
- test-beta: no saved entry is keyed to beta, and no verdict waits on
  it;
- `fuzz.yml` and `sweeps.yml`: a weekly entry of their own would evict
  an entry that the `ci` workflow needs;
- the microtests job: it restores the Linux `test` entry by the same
  key.

The loader fuzz inputs travel as an artifact. An artifact keeps 90
days and nothing evicts it. A cache entry shares the 10 GB pool with
the `ci` workflow, and one did not survive a week of pushes.

## Artifacts

| Artifact | Kept | Why |
| --- | --- | --- |
| Test durations and skipped lists (`junit-*`) | 14 days | Every push uploads its own. |
| Fuzz smoke findings of a red test leg | 90 days | A finding names its exact replay. |
| The decoder sweep's CLI binary | 1 day | Only the later jobs of the same run read it. |
| PPU census shards: each shard's per-opcode histogram and first finding words | 14 days | The merged census keeps their result. |
| The merged PPU census | 90 days | It is the one map of how much of the ISA the decoder implements. |
| SPU scan shards | 90 days | The SPU scan has no merge, so its shards are its result. |
| Scheduled fuzz results and sweep logs | 90 days | A finding names its exact replay. |
| Loader fuzz inputs | 90 days | The next run starts from them. |
| Loader fuzz crash inputs | 90 days | A crash input replays its finding. |
| Scheduled-skip run keys | 30 days | Only the next weekly scheduled run reads a key. |

## Failure classes

The `CI` job's `Class every leg` step runs `.github/ci_verdict.sh`, which prints one
row for each job: its result and, for a job that is not green, the
class of its failure. The class comes from the step conclusions and
timestamps of the jobs API, never from log text. The table explains
the verdict; it never changes it.

| Class | The job |
| --- | --- |
| `infrastructure` | Timed out, was cancelled by hand, or failed in a setup, cache, upload or post step |
| `test` | Failed in a `repository tests ...` step, or in a step named `cargo test ...` or `cargo nextest ...` |
| `compile/lint` | Failed in any other `repository ...` or `cargo ...` step, or in a `Validate workflow ...` step |
| `superseded` | Was cancelled on a ref where a newer run cancels an older one, no more than 5 minutes after the first newer run of the same workflow, branch and event was created |
| `running` | Had not finished when the script read it |

The step names are the interface. A check step is named
`repository <group>`, so the script classes its failure. A build check
runs as a group and a step of its own, so its failure classes as
`compile/lint`.

Only off `main` does a newer push cancel the older run, so only there is
a cancel read as `superseded`. On `main`, every commit keeps its run and
its verdict.

## Scheduled workflows

**A scheduled run that repeats the last successful scheduled run is
skipped.** `scheduled-skip.yml` keys a run by the commit, the toolchain
name and the exact rustc version that the name resolves to today. The
check holds only for deterministic jobs: the decoder sweep, the sweeps
and the fixed-seed fuzz jobs. A run started by hand always runs.
`loader-fuzz.yml` has no skip check, because each run grows the inputs
of the last run on `main`.

**Each long step stops itself 10 minutes inside its job's bound.** The
outcome step after it then names a timeout (exit 124), and the job
keeps its summary.

**The decoder sweep builds the CLI once.** One job builds it in release,
and each sweep job downloads the binary. Each job uses the build's
runner label, so it gets the Ubuntu release and the glibc that the
binary was linked against. The PPU census and the SPU scan each split
the 2^32 words into 16 shards. The PPU merge job fails when a part of
the space is missing or covered twice. The SPU coverage job checks the
same for the SPU shards.

**The fuzz and sweep jobs run on Linux and on Windows.** The oracles use
host `f64` arithmetic, so a result that depends on the platform is a
finding about the platform.

**The loader fuzz inputs grow across the runs on `main`.** The committed
seeds under `fuzz/seeds` start each target's set. A run restores the
newest inputs artifact that a run on `main` saved, fuzzes, minimizes,
and uploads the set for the next run. A run on another branch uploads
its own artifact, and no restore reads it.

## Local gates

**`ci.sh gate-tests`, `gate-docs` and `gate-full` are the operator's
per-branch gate.** `gate-tests` checks the compiled output. `gate-docs`
is the closing proof when only comments and prose changed since then.
`gate-full` runs both. The gate builds in two lanes, side by side:

- The gate and the operator's interactive builds use separate target
  directories, so neither invalidates the other.
- The debug lane links with `rust-lld` and no debuginfo.
- The release lane builds as the workflow does, with incremental
  compilation off, for the `allocation_counts` test (see `ci.sh`).
- The release tail is a few crates at opt-level 3, which leave most
  cores idle. The debug lane uses those cores.
- No test runs before both builds end, and the suites run one at a
  time. Tests beside the release build stalled on memory.
- Each lane tests the `decrypt` side first, the side that its build
  ends on. A switch of `decrypt` in one target directory recompiles the
  `cellgov` binary.

**`ci.sh push-gate <commit>` is the pre-push gate.** It runs every group
of the `ci` workflow, the `local` group, `check` on the MSRV, and the
Linux allocation gate in Docker, in a clean worktree. A tree that passed
on the same toolchains runs only `deny` again, because the advisory
database changes without the tree. The comments on `push_gate_key` and
`push_microtests` in `ci.sh` give the design.

**A local run differs from the workflow only in these points.** Keep
this list true when a group changes:

- The workflow sets `CARGO_PROFILE_DEV_DEBUG=0`, and `Swatinem/rust-cache`
  sets `CARGO_INCREMENTAL=0` in the jobs that use it. Neither changes a
  check.
- Each workflow job installs its own toolchain.
- The blocking test legs run the tests through nextest (`ci.sh`,
  `test_suite`).
- The pre-push gate runs the rustdoc lints through `rustdoc --check`
  (`ci.sh`, `rustdoc_lint`).
- The pre-push gate runs the microtests group in a Linux container with
  4 CPUs and at most 4 boots at once, on the host's version of
  `MICROTESTS_TOOLCHAIN` (`ci.sh`, `push_microtests`).

**`ci.sh data` is the operator's data run.** It runs every target and
test behind an external-data feature but the live-console suite, and
appends one line for each run to a ledger in the operator's store. The
private `external-data.yml` workflow runs `.github/external-data.sh` on
the self-hosted runner, which also runs the anchor sweep.

## Measurements

A measurement that sets a value stays beside that value in its file:
a timeout, a bound or a count. The others are here.

| What | Value | Where and when |
| --- | --- | --- |
| Cold debug test build, 4 jobs, by debuginfo | none 378 s; line tables 423 s; full 538 s | As of 2026-09-30, the operator's workstation (from the commit that recorded it) |
| Both test halves in one Windows job | over the 40-minute timeout | `main` at `0a8ad5a0d` |
| HTML rustdoc build, one core per crate | 21 s mean, 72 s at most, 1119 s over 53 units | One workstation, 2026-12-17, Rust 1.95.0 |
| Local gate debug test link after a `cellgov_core` edit | 12 s with `rust-lld` and no debuginfo; 136 s with `link.exe` and full debuginfo | As of 2026-11-04, the operator's workstation (from the commit that recorded it) |
| Local gate tests beside the release build | stalled 20 s at 35 GB of commit on a 32 GB host | As of 2026-11-04, the operator's workstation (from the commit that recorded it) |
| Local gate `decrypt` switch of the `cellgov` binary | about 20 s in release | As of 2026-11-04, the operator's workstation (from the commit that recorded it) |
| Decoder sweep: one shard's own work against the CLI compile | 1 to 43 s, against about 2 minutes in each of 33 jobs | Run 49152501298, 2026-12-13 |
| PPU census of the whole space | about 2 minutes on one core | As of 2026-09-22, the operator's workstation (from the commit that recorded it) |
| Fuzz reach: the SPU DMA-put claim, 768 cases per descriptor | 194 descriptors (149,000 cases): 20 s on Linux, 25 s on Windows | One workstation, 2026-10-21 |
| Fuzz `spu`: 1024 cases per descriptor on each instruction engine, 256 on each sequence engine | 194 descriptors (496,640 cases): 107 s on Linux, 124 s on Windows | One workstation, 2026-10-21 |
| Fuzz `ppu`: the same budget per descriptor | 396 descriptors (1,013,760 cases): 47 s on Windows | One workstation, 2026-10-29 |

The release time of each sweep job, on a Windows workstation. None comes
near the step's 170-minute bound, so no job is sharded.

| Job | What it covers | Time | Date |
| --- | --- | --- | --- |
| `round-trip` | Unpack, then `round_pack`, over every single-precision pattern | 78 s | 2026-10-21 |
| `divsqrt` | The single-precision square root in the four rounding modes over every positive finite operand | 1701 s | 2026-12-18 |
| `vmx-convert` | The four VMX word conversions over every word at scales 0 and 31 | 458 s | 2026-12-18 |
| `vmx-madd` | VMX multiply-add over every vA word, two vB/vC pairs, every mode | 1419 s | 2026-12-18 |
| `conversion` | The four SPU integer and float conversions over every operand | 241 s | 2026-10-21 |
| `estimates` | The estimate sequences over every fraction (three tests) | 37 s, 6 s and 9 s | 2026-10-21 |
| `compare` | The four SPU float compares over every first operand | 682 s | 2026-10-21 |
| `fesd` | `fesd` over every single | 129 s | 2026-10-21 |
| `fm` | `fm` over every first operand against the exact host product | 969 s | 2026-10-21 |
