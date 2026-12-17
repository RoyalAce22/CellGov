# Glossary

Term-by-term lookup for the vocabulary CellGov's public documents and
CLI output use. The narrative that ties these together is
[README.md](README.md); each entry links to the document that owns the
full description. A term that only one crate uses has its definition
in that crate's doc comments. When a definition here disagrees with
the code, the code wins.

**Address space.** One process's guest memory. Space 0 is the boot
process; a spawned child gets its own space, numbered from 1 in spawn
order, and equal addresses in different spaces never alias.
[guest_memory.md](../architecture/guest_memory.md#per-process-address-spaces)

**Anchor** (boot anchor). One cell's committed expected boot
behaviour: step count, outcome, and witness set, under
`tests/fixtures/<content-id>/cellgov/anchors/`. `boot bench` gates a
run against it; `dev record-anchors` is its only writer.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Archive** (LV2 archive). The text tables under `docs/reference/lv2/`
describing the LV2 syscall surface and CellGov's handling of it. SQLite
is built from them on demand and never committed.
[lv2/README.md](../reference/lv2/README.md)

**Atomic batch.** The effects one unit emits in one step, validated
and committed together. A fault or a validation rejection discards
the whole batch.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**`BENCH_*` line.** A stderr line the boot path emits with a named
counter. Each one is either tracked as a witness or listed as
diagnostic-only with its reason.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Boot override.** A `boot run` / `boot bench` flag that changes what
the boot does to the guest while composing the same cell, such as
`--skip-module-start`. The run identity names every override, so no
anchor gates such a run.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Budget.** The instruction allowance a unit gets per step (default
256). A distinct type from guest ticks and epochs; the three never
convert implicitly.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Byte parity.** At a converged checkpoint, whether the captured
regions are byte-identical modulo classified non-semantic
divergences: `equivalent`, `N non-semantic`, `M non-semantic + N
pending`, `M non-semantic + I identity + N pending`, or `--` when
convergence is `No`. Identity bytes derive from the console identity
and are never non-semantic, because guest code can branch on them.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Cell.** One title at one firmware version and one game version --
`(content_id, fw, game_ver)`. Every result is keyed by a cell, and a
title's manifest declares which cells exist.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Census.** The archive's extracted tables: for each ordinal on each
retail firmware version read, whether it exists, whether it is
implemented or a stub, and what gates it.
[lv2/README.md](../reference/lv2/README.md)

**Checkpoint.** The deterministic event at which an observation
stops: `ProcessExit`, `FirstRsxWrite`, or `PcReached`.
[README.md](README.md#checkpoints-where-an-observation-stops)

**Checkpoint manifest.** The TOML both runners share when capturing
an observation: the checkpoint kind and the named regions (with
their address spaces) to capture.
[comparison.md](../architecture/comparison.md)

**Clear sweep.** The pass every committed write runs over the
reservation table, dropping every other unit's reservation on a
covered cache line.
[synchronization.md](../architecture/synchronization.md#atomic-reservation-model)

**Commit pipeline.** The runtime's `commit_step`, which validates a
step's effects, applies them in emission order, dispatches the
syscall, advances the epoch and emits trace records.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Console profile.** A named hardware class the PS3 runner checks a
console against, kept in `tests/micro/console_profiles.toml`. It holds
only the facts that can change what a microtest observes, never names
a unit, and has no field for a console identifier.
[README.md](README.md#hardware-evidence)

**Contaminating divergence.** A result the runtime did not compute
(a fabricated success) that the guest consumes as truth. The null
backend exists so this cannot arise.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Convergence.** Whether CellGov reached the same architectural
state as RPCS3 at the checkpoint: same outcome, same captured
regions, same step count. `Yes` or `No (<reason>)`, independent of
byte parity.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Convergent honest gap.** An unmodeled path where CellGov's
not-implemented response already agrees with RPCS3, because RPCS3
diverges from hardware the same way. Not an implementation target.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Cross-runner agreement.** Two independent runners (CellGov, RPCS3,
a console, the project's recompiled binary) reaching the same
checkpoint with observations that agree.
[README.md](README.md#cross-runner-comparison)

**Cross-runner triple.** The generated fixture under one cell's
`tests/fixtures/<content-id>/cross_runner/fw-<ver>/<game-ver>/`
(`compare_report.txt`, `cross_runner_summary.json`, `REPRODUCTION.md`),
produced by `cellgov dev fixture-gen`. Always written with its
qualifier, because the identity triple shares nothing with it.
[title matrix](../reference/titles/README.md)

**Declared cell.** A cell a title's manifest names: its reference cell
and every `[[bench.matrix]]` row. The gate and the generated documents
read the declared set, and `dev record-anchors` refuses any other cell.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Declared high-level divergence.** A firmware initializer CellGov
answers with a seeded result instead of running to completion,
because the path depends on a process CellGov does not model.
[boot.md](../architecture/boot.md#userspace-surface-firmware-loaded)

**Determinism check.** Two CellGov runs of the same input producing
byte-identical observations and state traces;
`RuntimeMode::DeterminismCheck` pays state-hash overhead to check it.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**`DivergenceClass`.** A structurally grounded rule (ELF header
reconstruction, GOT slot layout, ...) under which a byte difference
classifies as non-semantic. There are no per-title "trust me" lists.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Divergent honest gap.** An unmodeled path where RPCS3 delivers a
real result and CellGov returns not-implemented. An implementation
target: model it and the gap closes.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Effect.** The only way an execution unit changes guest-visible
state (`SharedWriteIntent`, `MailboxSend`, `DmaEnqueue`, ...),
collected per step and committed as an atomic batch.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Epoch.** The commit counter; advances once per committed batch.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Execution unit.** A PPU or SPU interpreter instance driven through
the `ExecutionUnit` trait. It runs until it yields, emits effects,
and never writes committed memory directly.
[execution_units.md](../architecture/execution_units.md)

**Fault-driven mode.** `RuntimeMode::FaultDriven`: the boot mode that
pays no trace overhead. The other modes are `DeterminismCheck` and
`FullTrace`.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Fingerprint.** The register fields (`cellgov_exec::PpuFingerprint`,
`cellgov_exec::SpuFingerprint`) that a unit's state hash digests and
its full-state snapshot records.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Floor.** The firmware a title's own `PARAM.SFO` asks for, carried in
the manifest as `[title] system_ver`. It is metadata: a boot below it
warns, but it names no cell.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Guest ticks.** Guest time in cycles of the 3.192 GHz core clock,
counted per unit from its own steps' cost. Never wall-clock time.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Hardware capture.** A committed answer from a console under a named
console profile, with its observation and provenance, under
`tests/micro/<subsystem>/<name>/ps3/<profile>/`.
[README.md](README.md#hardware-evidence)

**Honest divergence.** A gap where CellGov reported not-implemented
through the null backend rather than fabricating a result. It splits
into divergent and convergent honest gaps.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Identity triple.** The `(firmware, title, game version)` statement
that every machine artifact a boot writes embeds, naming the cell the
run composed. Always written with its qualifier; a bare "triple" is
this or the cross-runner triple.
[title_harness.md](../architecture/title_harness.md#version-selection)

**Invariant break.** A named host-side diagnostic (`HostInvariantBreak`
trace record) for a path the model does not cover, such as
`dispatch.unsupported_stub`. Never a silent default.
[lv2_host.md](../architecture/lv2_host.md#null-backend-for-unmodeled-syscalls)

**LV2.** The PS3 kernel. `cellgov_lv2` models its state machine and
syscall surface behind the `Lv2Runtime` trait.
[lv2_host.md](../architecture/lv2_host.md)

**Microtest.** A PSL1GHT-compiled C test under `tests/micro/<subsystem>/<name>/`
that runs end-to-end as an LV2-driven scenario, with scenario
observations from both RPCS3 decoders.
[microtests.md](../architecture/microtests.md)

**Null backend.** The dispatch policy for unmodeled syscalls: an
ABI-honest, per-syscall, traced "not implemented" response
(typically `CELL_ENOSYS`), never a blanket `CELL_OK`.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Observation.** The typed, JSON-serialisable record of everything
the guest did that is observable from outside the CPU, captured at
a checkpoint. Runner-independent.
[README.md](README.md#what-cellgov-produces-observations)

**Oracle.** The role CellGov's interpreter plays for static
recompilation: the source of ground-truth observations that a static
recompiler, and every faster execution tier, must reproduce. CellGov is set up to use a real PS3 as its reference, and
it also compares with recorded RPCS3 observations.
[README.md](README.md#why-this-matters-for-static-recomp)

**Oracle-mode config.** The RPCS3 configuration (null video and
audio renderers, LLVM PPU and SPU decoders) under which an RPCS3
dump counts as an oracle. The bridge refuses dumps from any other.
[comparison.md](../architecture/comparison.md#oracle-mode-config-contract)

**Outcome.** How a run ended: `ProcessExit`, `Completed`, `Timeout`
(the `MaxSteps` budget cap), `Fault`, or a checkpoint hit. The first
field convergence compares.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Overlay** (local overlay). Data specific to one operator or
checkout, kept under `vfs/.cellgov/` and never in a tracked file.
[lv2/README.md](../reference/lv2/README.md)

**Owner class.** Who writes an archive table and under what
discipline: extracted, generated, curated or attributed.
[lv2/README.md](../reference/lv2/README.md)

**Pending byte.** A divergent byte no `DivergenceClass` covers yet.
It is investigation backlog and counts as no regression.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Per-arm fidelity.** How much real LV2 behaviour each modeled
syscall arm reproduces, tagged in `cellgov_lv2::request::fidelity`
and rendered to the [LV2 archive](../reference/lv2/README.md).
[lv2_host.md](../architecture/lv2_host.md#null-backend-for-unmodeled-syscalls)

**Predecoded shadow.** The PPU's per-instruction decode cache over
the main text region, with idiom rewrites and fused two-instruction
dispatches.
[execution_units.md](../architecture/execution_units.md#predecoded-instruction-shadow)

**Provisional read.** A read from a `ReservedZeroReadable` region: it
returns zero, is counted and traced, and an observation never carries
its bytes.
[guest_memory.md](../architecture/guest_memory.md#region-access-modes)

**PRX / SPRX / SELF / PUP.** PS3 binary formats. A PRX is a
relocatable module; an SPRX is its SCE-wrapped (encrypted) form; a
SELF is an SCE-wrapped executable; the PUP is the firmware update
package `cellgov firmware install` unpacks into the VFS.
[workspace.md](../architecture/workspace.md#per-crate-responsibilities)

**Reference cell.** The cell a title's headline row is measured at:
the reference firmware times the base install. Never chosen per title.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Reference firmware.** The one firmware every title is measured at
(`cellgov_boot::manifest::REFERENCE_FIRMWARE`), whatever a title's
floor.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Reference profile.** The console profile the committed assertions
are held to, named by the `reference` key of
`tests/micro/console_profiles.toml`. An emulator answer that differs
from a capture under it is a peer and is never copied into CellGov.
[README.md](README.md#hardware-evidence)

**Region.** One contiguous range of a guest address space with a
label, page-size class, and access mode (`ReadWrite`,
`ReservedZeroReadable`, `ReservedStrict`).
[guest_memory.md](../architecture/guest_memory.md)

**Reservation.** The load-reserve / store-conditional state shared
by PPU `lwarx` / `stwcx.` and SPU `MFC_GETLLAR` / `MFC_PUTLLC`, on
128-byte lines.
[synchronization.md](../architecture/synchronization.md#atomic-reservation-model)

**RPCS3 bridge.** The dump hook patch for RPCS3 plus
`rpcs3_to_observation`, which turns a memory dump into an
`Observation`. A verification-time tool; CellGov has no build or
runtime dependency on RPCS3.
[comparison.md](../architecture/comparison.md#rpcs3-bridge)

**Runner.** Anything that produces an `Observation`, named by the
runner string in its metadata: `cellgov` and `cellgov-boot` for
CellGov, `rpcs3-interpreter` and `rpcs3-llvm` for the RPCS3 bridge,
`ps3-cex` for the PS3 runner.
[comparison.md](../architecture/comparison.md)

**RSX mirror / consume.** Two manifest flags. `[rsx] mirror = true`
lands put-pointer writes instead of tripping `FirstRsxWrite`;
`[rsx] consume = true` also runs the FIFO consumer.
[rsx.md](../architecture/rsx.md#rsx-cpu-side-completion)

**`RUN_IDENTITY` line.** The one machine-readable stderr line a boot
prints naming the identity triple it composed. A parent process reads
its child's triple from this line, so a child that composed something
else is caught.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Scenario observation.** RPCS3's answer for one synthetic scenario
under `tests/scenario_observations/<scenario>/`, recorded once per
RPCS3 decoder so the two can be checked against each other.
[README.md](README.md#three-committed-reference-trees)

**Schedule exploration.** Replaying a run under alternate legal
schedules within bounds and classifying the result as
`ScheduleStable`, `ScheduleSensitive`, or `Inconclusive`.
[schedule_exploration.md](../architecture/schedule_exploration.md)

**Semantic / non-semantic divergence.** A byte difference is
semantic when the program would behave differently on a real PS3,
non-semantic when no guest code reads the byte or acts on it.
[README.md](README.md#semantic-vs-non-semantic-divergence)

**Shared mapping.** A cross-process segment registered as a set of
`(space, base)` views; a committed write through one view fans out
to all.
[guest_memory.md](../architecture/guest_memory.md#per-process-address-spaces)

**State hash.** The per-commit digest of committed memory and sync
state. Every `Lv2State` field folds into it or is a compile error.
[lv2_host.md](../architecture/lv2_host.md)

**Step.** One scheduler selection plus one `run_until_yield` plus
one commit. Step counts are the unit of anchors, checkpoints, and
divergence localization.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Store entry.** One installed firmware version or one installed
title version under `vfs/`, described by its install record. Each half
of the identity triple is read from the entry it names.
[title_harness.md](../architecture/title_harness.md#version-selection)

**Title manifest.** The TOML under `title_manifests/<content-id>.toml`
that registers a title: source kind, EBOOT candidates, checkpoint
kind, RSX flags, content blobs.
[title_harness.md](../architecture/title_harness.md)

**Trace.** The binary step-by-step execution record. Used for
divergence localization; distinct from an observation, which is a
snapshot at a checkpoint.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Trampoline** (unresolved-import). The guest-resident OPD the PRX
loader patches into a GOT slot whose NID matched no firmware export;
calling it raises a named diagnostic instead of a jump into junk.
[boot.md](../architecture/boot.md#boot-pipeline)

**VFS.** The CellGov-owned PS3 filesystem layout under `vfs/`
(`dev_flash` for firmware, `dev_hdd0` for installed titles,
`dev_bdvd` for disc images), populated by the install commands.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Witness.** A named counter in a title's anchor with a class:
`exact`, `at-least`, `absent`, or `informational`.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Zoom.** The bounded-window full-state stream and the
`cellgov diff zoom` lookup that names which fingerprint fields differ
at a step `diverge` flagged.
[comparison.md](../architecture/comparison.md#per-step-divergence-localization)
