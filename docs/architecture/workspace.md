# Workspace

## Workspace shape

The library crates, the application binaries under `apps/`, and the
two bridge crates under `bridges/` form a strict layered DAG:
primitives at the bottom, consumers at the top, no backward edges.

<!-- workspace-gen:dag:start -->

```mermaid
graph BT
  subgraph ABI
    ps3_abi
  end
  subgraph Primitives
    time; float; event; diag; mem; dma; sync; effects
  end
  subgraph Execution boundary
    exec; trace
  end
  subgraph Models and interpreters
    lv1; lv2; ppu; spu
  end
  subgraph Runtime
    core
  end
  subgraph Archive format
    archive
  end
  subgraph Offline analysis
    lv2_archive; lv1_archive; facts_archive
  end
  subgraph Host tooling
    ref_db; micro_suite; terminal; testkit; observation; compare; explore; fuzz; install; log; runner_ps3; boot
  end
  subgraph Binaries
    cli; rpcs3_to_observation
  end

  ps3_abi --> time
  time --> event
  event --> diag
  event --> dma
  mem --> dma
  event --> sync
  mem --> sync
  dma --> effects
  sync --> effects
  diag --> exec
  effects --> exec
  event --> trace
  diag --> lv1
  effects --> lv1
  diag --> lv2
  effects --> lv2
  exec --> ppu
  float --> ppu
  exec --> spu
  float --> spu
  exec --> core
  lv1 --> core
  lv2 --> core
  trace --> core
  ps3_abi --> archive
  archive --> lv2_archive
  lv2 --> lv2_archive
  archive --> lv1_archive
  lv1 --> lv1_archive
  archive --> facts_archive
  facts_archive --> ref_db
  lv1_archive --> ref_db
  lv2_archive --> ref_db
  core --> testkit
  micro_suite --> testkit
  ppu --> testkit
  mem --> observation
  micro_suite --> observation
  trace --> observation
  observation --> compare
  testkit --> compare
  core --> explore
  ppu --> fuzz
  spu --> fuzz
  ps3_abi --> install
  terminal --> install
  diag --> log
  log --> runner_ps3
  observation --> runner_ps3
  compare --> boot
  install --> boot
  log --> boot
  spu --> boot
  boot --> cli
  explore --> cli
  fuzz --> cli
  ref_db --> cli
  runner_ps3 --> cli
  compare --> rpcs3_to_observation
```

<!-- workspace-gen:dag:end -->

### The ABI leaf

`cellgov_ps3_abi` is the leaf for PS3 ABI source-of-truth values and
the pure functions over them. It holds no guest state, does no I/O
and depends on nothing in the workspace. It contains:

- the values: NIDs, errnos, struct layouts, syscall numbers, LV1
  hypercall numbers and status codes, ELF/PRX layout, hardware
  constants
- the pure functions over them: the NID derivation, the
  syscall-namespace split, the stub instruction encoders

Every layer that consumes PS3 ABI literals depends on it.
`cellgov_install` depends on it alone.

### Structural rules

Ten structural rules:

- `cellgov_lv2` does not depend on `cellgov_core`. The runtime calls
  the host through the narrow `Lv2Runtime` trait, and the host never
  reaches back. Nor does `cellgov_lv2` share a build edge with
  `cellgov_ppu`; only `cellgov_ppu`'s tests use it. The LV2 archive is
  a separate crate; see [The archive crates](#the-archive-crates).
  CellGov's hypervisor, `cellgov_lv1`, keeps the same rules, and
  neither of `cellgov_lv1` and `cellgov_lv2` depends on the other.
- `cellgov_ppu` and `cellgov_spu` are leaves of the library DAG. They
  plug in through the `ExecutionUnit` trait in `cellgov_exec`. The
  runtime drives any `T: ExecutionUnit` without naming concrete types.
- `cellgov_explore` sits above `cellgov_core` and never modifies the
  runtime model. It drives the runtime through `Runtime::step` /
  `commit_step` / `set_scheduler`.
- `cellgov_terminal` is a host-tooling leaf, in the tree but outside
  the runtime DAG -- the same standing as `cellgov_testkit`. It has no
  workspace dependency, and no runtime crate depends on it.
  *Why:* it reads the host clock, the process environment and the
  console size, so no guest-visible path reaches it.
- `cellgov_diag` holds the record of a message: its level, the step, thread
  and pc it is from, and its typed fields. It does no I/O. A runtime crate
  returns an `Event`, which has no level; the host crate gives it one.
  *Why:* the host decides what a message means and where it goes.
- `cellgov_log` holds the form and the words of a log, and the log files of
  a run. It depends on `cellgov_diag` and `cellgov_ps3_abi` alone. It makes
  the text of a record and shows the names of its numbers.
  It writes files, so it is above the host line. No runtime crate depends
  on it, directly or through another crate, and `host_line_guard` checks
  that. The command gives it its command line and the function that shows a
  warning, so the crate opens no terminal.
  *Why:* a change of the form of a log then touches one crate.
- `cellgov_boot` owns the PS3 process boot and the two step drivers.
  It sits above `cellgov_core` and `cellgov_install` and below
  `cellgov_cli`. `cellgov_boot`'s dependency on `cellgov_install`
  points at a library that happens to live under `apps/`; the edge
  runs the same direction as `cellgov_cli`'s. `cellgov_boot` writes to
  no console and ends no process:
  - a refusal is a `BootError`
  - every message is a `cellgov_diag` record for a caller-supplied `BootSink`

  *Why:* the CLI decides where each channel lands and what status a
  refusal exits with.
- `cellgov_install` is a library, and the only crate that pulls the
  crypto crates, which its default-off `decrypt` feature links; its
  crate documentation lists what it holds.
- `cellgov_cli` builds the workspace's one binary, `cellgov`, and is a
  thin shim over the library crates; its crate documentation states
  which concerns it keeps and when a function belongs in a library.
  Its `commands` directory mirrors the command tree: a directory for each
  noun, and a file or directory for each verb. A new verb is one new file
  and its lines in the `mod.rs` of its noun.
- `runner_ps3` links no runtime. It reaches the console over
  `std::net` and depends on `cellgov_log`, `cellgov_observation` and
  `cellgov_ps3_abi` alone; `runner_footprint_guard` fails if its normal
  dependencies reach `cellgov_core`, `cellgov_ppu`, `cellgov_lv1`,
  `cellgov_lv2` or `cellgov_testkit`. `cellgov_cli` depends on it for `cellgov ps3`.
  *Why:* the runner sits beside a console and runs no guest code.

### The archive crates

`cellgov_archive` holds the table format that every reference archive
uses: the table specs, the loader, the renderer and the SQL. It also
holds the firmware table, which every archive refers to, and the PUP
table, which only the LV1 and LV2 archives refer to. Each archive crate
depends on it, and it depends on none of them.

The LV2 archive is its own crate, `cellgov_lv2_archive`. It reads
`cellgov_lv2`'s request classification and fidelity map, and nothing
in `cellgov_lv2` depends on it.
*Why:* a census change does not rebuild the runtime.

The archive defines its own row types and the rules that merge and
check them. The mapping from `cellgov_ppu`'s kernel and caller
classifications into those rows sits above both crates, in the
commands that extract them.

The lv1 hypercall and repository censuses are a second archive crate,
`cellgov_lv1_archive`, over `docs/reference/lv1/`. It reads
`cellgov_lv1`'s answered numbers, and nothing in `cellgov_lv1` depends
on it.

The reverse-engineered facts are a third archive crate,
`cellgov_facts_archive`, over `docs/reference/facts/`. It depends on
`cellgov_archive` alone, and no runtime crate depends on it.

The three archives are siblings: none has a normal dependency on
another. Their drift tests read each other's tables through
dev-dependencies.

`cellgov_ref_db` builds `docs/reference/ref.db` from all three archives.
Only `cellgov_cli` may use the database crate. Its query connections
open the file read-only.

### Features and CI

The workspace has no runtime dependency on RPCS3. `cellgov_compare`
gates its RPCS3 process-spawning runner behind the default-on
`rpcs3-runner` feature; an importer that wants only the `Observation`
schema and the comparison functions builds with
`default-features = false`.

The other features (`installed-*-tests`, `*-dumps`, `*-microtests`)
select test suites that read local dumps or built fixtures. A build
needs none of them, and `--all-features` fails without those assets.

CI runs these commands on Linux; the build and the tests also run on Windows:

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
```

It also runs the release tests with `--features cellgov_cli/decrypt`.
Both test runs go through `cargo-nextest` with a per-test timeout, and
both include the bounded fuzz smoke set (`cellgov dev fuzz smoke`). On
Linux, CI also tests `cellgov_compare` with `--no-default-features`. A
weekly workflow runs the `cargo fuzz` targets over the ELF, PRX and SPU
image parsers from [fuzz/](../../fuzz/README.md) on a nightly
toolchain. [ci.md](ci.md) describes each workflow, its toolchain and its
cache, and the local gates.

### Direct external dependencies

The table below lists each crate's direct external dependencies, taken
from `cargo metadata`. Test-only, build-only, and target-specific
dependencies are intentionally absent. The workspace lints set
`unsafe_code = "deny"`.

<!-- workspace-gen:external:start -->

| Crate                   | Direct external dependencies                                               |
| ----------------------- | -------------------------------------------------------------------------- |
| `cellgov_ps3_abi`       | none                                                                       |
| `cellgov_micro_suite`   | thiserror                                                                  |
| `cellgov_testkit`       | tempfile, thiserror                                                        |
| `cellgov_core`          | strum, thiserror                                                           |
| `cellgov_diag`          | none                                                                       |
| `cellgov_event`         | strum                                                                      |
| `cellgov_time`          | derive_more, serde                                                         |
| `cellgov_dma`           | thiserror                                                                  |
| `cellgov_mem`           | derive_more, serde, thiserror                                              |
| `cellgov_effects`       | none                                                                       |
| `cellgov_sync`          | derive_more                                                                |
| `cellgov_exec`          | strum, thiserror                                                           |
| `cellgov_lv1`           | thiserror                                                                  |
| `cellgov_lv2`           | num_enum, strum, thiserror                                                 |
| `cellgov_trace`         | num_enum, strum, thiserror                                                 |
| `cellgov_ppu`           | derive_more, strum, thiserror                                              |
| `cellgov_float`         | thiserror                                                                  |
| `cellgov_compare`       | serde, serde_json, strum, thiserror, toml                                  |
| `cellgov_observation`   | serde, serde_json, sha2, strum, thiserror, toml                            |
| `cellgov_spu`           | strum, thiserror                                                           |
| `cellgov_explore`       | serde, serde_json, strum, thiserror                                        |
| `cellgov_facts_archive` | thiserror                                                                  |
| `cellgov_archive`       | thiserror                                                                  |
| `cellgov_lv1_archive`   | thiserror                                                                  |
| `cellgov_lv2_archive`   | strum, thiserror                                                           |
| `cellgov_boot`          | serde, serde_json, strum, thiserror, toml                                  |
| `cellgov_install`       | aes, cbc, ctr, flate2, hmac, serde, sha1, sha2, thiserror, toml            |
| `cellgov_terminal`      | ctrlc, terminal_size                                                       |
| `cellgov_log`           | flate2, thiserror                                                          |
| `cellgov_ref_db`        | rusqlite, tempfile, thiserror                                              |
| `cellgov_fuzz`          | serde, serde_json, thiserror                                               |
| `cellgov_cli`           | clap, clap_complete, filebuffer, serde, serde_json, strum, thiserror, toml |
| `runner_ps3`            | serde, serde_json, strum, thiserror, toml                                  |
| `rpcs3_to_observation`  | serde, serde_json, thiserror, toml                                         |

<!-- workspace-gen:external:end -->

## Per-crate responsibilities

| Crate | Responsibility |
| --- | --- |
| `cellgov_ps3_abi` | PS3 / Cell / PowerPC external-ABI facts and pure functions over them; no workspace dependencies. |
| `cellgov_time` | Distinct guest-tick, budget and epoch types so guest time never becomes wall time. |
| `cellgov_float` | Integer soft-float for every guest-observable floating-point result, with no host float arithmetic. |
| `cellgov_event` | Unit, event and mailbox identifiers, priority classes and the event ordering key. |
| `cellgov_mem` | Guest memory: committed regions, staged writes and the content hash. |
| `cellgov_sync` | Mailboxes, signal registers, barrier ids and the atomic reservation table. |
| `cellgov_dma` | DMA completion queue with pluggable latency models. |
| `cellgov_effects` | The `Effect` packets execution units emit and the commit pipeline consumes. |
| `cellgov_exec` | The `ExecutionUnit` seam between architecture interpreters and the runtime. |
| `cellgov_trace` | Binary trace records with a strict tag and layout contract. |
| `cellgov_lv1` | CellGov's hypervisor: answers LV1 hypercalls in lv1's place, without running lv1. |
| `cellgov_lv2` | LV2 model: registries, thread tables, sync primitives, filesystem store and syscall dispatch. |
| `cellgov_archive` | The table format, its SQL, and the firmware and PUP tables that the archives share; text only. |
| `cellgov_lv2_archive` | The LV2 syscall archive tables under `docs/reference/lv2/` and their rules; text only. |
| `cellgov_lv1_archive` | The LV1 hypercall and repository censuses under `docs/reference/lv1/`; text only. |
| `cellgov_facts_archive` | The fact, citation and tag tables under `docs/reference/facts/` and their rules; text only. |
| `cellgov_ref_db` | Builds and queries the shared reference database. |
| `cellgov_core` | The runtime: deterministic step loop, commit pipeline and scheduling. |
| `cellgov_ppu` | PPU interpreter and the ELF64, SPRX and PRX loaders. |
| `cellgov_spu` | SPU interpreter and SPU ELF loader. |
| `cellgov_fuzz` | Deterministic PPU, SPU and loader fuzz engines; the caller owns host policy. |
| `cellgov_testkit` | Scenario fixtures, the test runner and scratch directories for workspace tests. |
| `cellgov_diag` | The record of a message for the log: level, place and typed fields; no I/O. |
| `cellgov_log` | The form of a log, and the log files of a run. |
| `cellgov_terminal` | Terminal capability detection and the shared progress bar for the host tools. |
| `cellgov_micro_suite` | The microtest suite's layout: each microtest and console capture found by ID. |
| `cellgov_observation` | The observation schema and its surrounding records, with no runtime behind them. |
| `cellgov_compare` | Comparison over observations: runner adapters, diffs, divergence scans and classifiers. |
| `cellgov_boot` | The PS3 process boot from title ELF and firmware tree to a runnable runtime. |
| `cellgov_explore` | Bounded schedule exploration with conflict-aware pruning. |
| `cellgov_cli` | The workspace's one binary, `cellgov`: a thin shim over the library crates. |
| `cellgov_install` | PS3 firmware and SELF decrypter library: PUP, SCE, SELF and TAR, plus the installers. |
| `bridges/runner_ps3` | The PS3 runner: runs a microtest on a retail console and captures its observation. |
| `bridges/rpcs3_to_observation` | Adapter from an RPCS3 dump to `Observation` JSON, outside the default build. |
