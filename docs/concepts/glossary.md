# Glossary

Term-by-term lookup for the vocabulary CellGov's documents use. The
narrative that ties these together is [README.md](README.md); each
entry links to the document that owns the full description. When a
definition here disagrees with the code, the code wins.

**Address space.** One process's guest memory. Space 0 is the boot
process; a spawned child gets its own `GuestMemory`, numbered from 1
in spawn order. Equal numeric addresses in different spaces never
alias. [guest_memory.md](../architecture/guest_memory.md#per-process-address-spaces)

**Anchor** (boot anchor). One cell's committed expected boot
behaviour: step count, outcome, and witness set in
`tests/fixtures/<content-id>/cellgov/anchors/fw-<ver>/<game-ver>/boot_summary.json`.
`boot bench` gates a run against the anchor of the cell it composed;
`dev record-anchors` is its only writer.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Archive** (LV2 archive). The text tables under `docs/reference/lv2/`
describing the LV2 syscall surface and CellGov's handling of it,
each owned by one owner class. SQLite is built from them on demand
and never committed.
[lv2/README.md](../reference/lv2/README.md)

**Atomic batch.** The effects one unit emits in one step, validated
and committed together. A fault or a validation rejection discards
the whole batch; the rest of the system sees nothing the unit tried
to do. [runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**`BENCH_*` line.** A stderr line the boot path emits with a named
counter. Every such line is either tracked as a witness or listed as
diagnostic-only with the reason.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Boot override.** A `boot run` / `boot bench` flag that changes what
the boot does to the guest while composing the same cell:
`--skip-module-start`, `--force-system-authid`, `--prx-base`,
`--disable-module-start-hle-stubs`. The run identity names every
override a run applied, so no anchor gates such a run and
`dev record-anchors` refuses to file one.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Budget.** The instruction allowance a unit gets per step (default
256). A distinct type from guest ticks and epochs; the three never
convert implicitly.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Byte parity.** At a converged checkpoint, whether the captured
regions are byte-identical modulo classified non-semantic
divergences: `equivalent`, `N non-semantic`, `M non-semantic + N
pending`, or `--` when convergence is `No`.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Cell.** One title at one firmware version and one game version --
`(content_id, fw, game_ver)`. Every result is keyed by a cell, and a
title's manifest declares which cells exist.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Census.** The archive's extracted tables: for each ordinal on each
retail firmware version read, whether the ordinal exists, whether it
is implemented or a stub, and what gates it. Keyed by the firmware's
PUP hash, the same measurement the install record carries.
[lv2/README.md](../reference/lv2/README.md)

**Checkpoint.** The deterministic event at which an observation
stops. Kinds: `ProcessExit` (the guest called `sys_process_exit`),
`FirstRsxWrite` (first PPU write to the RSX region or the RSX
put-pointer in the context window), and `PcReached` (a specific PC, for manifest-driven
exploration).
[README.md](README.md#checkpoints-where-an-observation-stops)

**Checkpoint manifest.** The TOML both runners share when capturing
an observation: the checkpoint kind and the named regions (with
their address spaces) to capture.
[comparison.md](../architecture/comparison.md)

**Clear sweep.** The pass every committed write runs over the
reservation table, dropping every other unit's reservation on a
covered cache line. Fires from `SharedWriteIntent`, `ConditionalStore`,
and DMA completion.
[synchronization.md](../architecture/synchronization.md#atomic-reservation-model)

**Commit pipeline.** The runtime's `commit_step`: validate effects,
stage `SharedWriteIntent` bytes, drain them atomically, apply the
remaining effects in emission order, dispatch the syscall, advance
the epoch, fire due wakes, emit trace records.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Console profile.** A named hardware class the PS3 runner checks a
console against, kept in `tests/micro/console_profiles.toml`. It
holds only hard fields, the facts that can change what a microtest
observes (board family, kernel, system software, custom firmware,
Cobra version); a console that fails one is refused. It never names a
unit, and has no field for a console identifier.
[README.md](../../README.md#hardware-evidence)

**Contaminating divergence.** A result the runtime did not compute
(a fabricated success) that the guest consumes as truth, after which
downstream behaviour is wrong undetectably. The null backend exists
so this cannot arise.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Convergence.** Whether CellGov reached the same architectural
state as RPCS3 at the checkpoint: same outcome, same captured
regions, same step count within tolerance. `Yes` or
`No (<reason>)`. Independent of byte parity.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Convergent honest gap.** An unmodeled path where CellGov's
not-implemented response already agrees with RPCS3, because RPCS3
diverges from hardware the same way. A coincidence of two gaps, not
a match CellGov aimed for. Not an implementation target: the
comparison surfaces nothing to chase.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Cross-runner agreement.** Two independent runners (CellGov, RPCS3,
a future recompiled binary) reaching the same checkpoint with
observations that agree.
[README.md](README.md#cross-runner-comparison)

**Cross-runner triple.** The generated fixture under one cell's
`tests/fixtures/<content-id>/cross_runner/fw-<ver>/<game-ver>/`:
`compare_report.txt`, `cross_runner_summary.json`, `REPRODUCTION.md`,
beside the hand-maintained `NOTES.md`. Produced by `cellgov dev
fixture-gen`. Always written with its qualifier: a bare "triple" is
this or the identity triple, and the two share nothing.
[title matrix](../reference/titles/README.md)

**Declared cell.** A cell a title's manifest names: the reference
cell a title with a floor declares, plus every `[[bench.matrix]]` row. The
registry declares every cell; the gate and the generated documents
read the declared set rather than enumerating the store, and
`dev record-anchors` refuses a cell no manifest declares.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Declared high-level divergence.** A firmware initializer CellGov
answers with a seeded result instead of running to completion,
because the path depends on a process CellGov does not model, e.g.
`cellSysutil_Library`'s `module_start`.
[boot.md](../architecture/boot.md#userspace-surface-firmware-loaded)

**Determinism check.** Two CellGov runs of the same input producing
byte-identical observations and state traces. `RuntimeMode::DeterminismCheck`
pays state-hash overhead at commit boundaries to make that checkable.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**`DivergenceClass`.** A structurally grounded rule (ELF header
reconstruction, GOT slot layout, ...) under which a byte difference
classifies as non-semantic. Pending bytes wait for a class to land;
no per-title "trust me" lists.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Divergent honest gap.** An unmodeled path where RPCS3 delivers a
real result and CellGov returns not-implemented. An implementation
target: model it and the gap closes.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Effect.** The only way an execution unit changes guest-visible
state. Thirteen variants (`SharedWriteIntent`, `MailboxSend`,
`DmaEnqueue`, `WaitOnEvent`, `ReservationAcquire`,
`ConditionalStore`, `RsxLabelWrite`, ...), collected per step and
committed as an atomic batch.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Epoch.** The commit counter; advances once per committed batch.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Execution unit.** A PPU or SPU interpreter instance driven through
the `ExecutionUnit` trait. It runs until it yields, emits effects,
and never writes committed memory directly.
[execution_units.md](../architecture/execution_units.md)

**Fault-driven mode.** `RuntimeMode::FaultDriven`: the boot mode
that pays no trace overhead and takes the trivial-step fast path.
The other modes are `DeterminismCheck` and `FullTrace`.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Firmware closure.** The set of firmware SPRX modules a title's
boot loads: for a game, the provider closure of the namespaces its
binary statically imports; for a firmware executable, every viable
module in the install. Derived by `select_import_closure`.
[execution_units.md](../architecture/execution_units.md#execution-units)

**Fingerprint.** The field list (`cellgov_exec::PpuFingerprint`:
GPR, LR, CTR, XER, CR, reservation, FPSCR, VRSAVE, FPR, VR, VSCR)
that `PpuStateHash` digests and `PpuStateFull` snapshots. The PC and
TB are outside it. The SPU's list,
`cellgov_exec::SpuFingerprint` (registers, FPSCR, LSLR, IE, SRR0,
reservation), is what `SpuStateHash` digests and `SpuStateFull` with
`SpuRegisters` snapshots.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Floor.** The firmware a title's own `PARAM.SFO` asks for
(`PS3_SYSTEM_VER`), carried in the manifest as `[title] system_ver`.
Metadata: the install records it, a boot below it warns, and the title
index shows it, but it names no cell. A manifest may declare the title
at its floor as a drift study.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Guest ticks.** Guest time in cycles of the 3.192 GHz core clock.
Each unit keeps its own count, advanced by its own steps' cost: 3.192
ticks per retired PPU instruction, and one tick per SPU pipeline
cycle.
Never wall-clock time; CellGov has no host-time dependency.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Hardware capture.** A committed answer from a console under a named
console profile: the result frame, its observation, a redacted
transcript, and a provenance block (profile, observed console facts,
capture date, source and binary hashes, harness revision), under
`tests/micro/<subsystem>/<name>/ps3/<profile>/`.
[README.md](../../README.md#hardware-evidence)

**Honest divergence.** A gap where CellGov reported not-implemented
through the null backend rather than fabricating a result. Whether
the runners' observations differ splits it into divergent and
convergent honest gaps. [README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Identity triple.** The `(firmware, title, game version)` statement
every machine artifact a boot writes embeds -- anchors, boot history
lines, observations, summaries, and the header record of a state
trace. The firmware half comes from the selected store entry's
record; the game half from the record and `PARAM.SFO` of the tree
that leads the executable probe. It names, from inside the file,
the cell the run composed, so a file's directory and its contents
can be held against each other. Two runs with different identity
triples make a cross-triple comparison: every comparator says so
before its verdict and never exits on it. A half is absent when no
store entry names it. Always written with its qualifier; a bare
"triple" is this or the cross-runner triple.
[title_harness.md](../architecture/title_harness.md#version-selection)

**Invariant break.** A named host-side diagnostic (`HostInvariantBreak`
trace record) for a path the model does not cover, such as
`dispatch.unsupported_stub`. Counted as witnesses; never a silent
default. [lv2_host.md](../architecture/lv2_host.md#null-backend-for-unmodeled-syscalls)

**LV2.** The PS3 kernel. `cellgov_lv2` models its state machine and
syscall surface; the host is reached only through the `Lv2Runtime`
trait and answers through `Lv2Dispatch`.
[lv2_host.md](../architecture/lv2_host.md)

**Microtest.** A PSL1GHT-compiled C test under `tests/micro/<subsystem>/<name>/`
that runs end-to-end as an LV2-driven scenario, with scenario
observations from both RPCS3 decoders.
[microtests.md](../architecture/microtests.md)

**Null backend.** The dispatch policy for unmodeled syscalls: an
ABI-honest, per-syscall, traced "not implemented" response
(typically `CELL_ENOSYS`), never a blanket `CELL_OK`.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Object table.** The ids lv1 keeps for one partition. lv1 gives each
new event receive port, irq outlet, logical SPE and virtual address
space the lowest id that is free in it. Each id is held by an object,
free, or released. A captured id is lv1's answer to a call only while
every lower id is held. [lv1/README.md](../reference/lv1/README.md)

**Observation.** The typed, JSON-serialisable record of everything
the guest did that is observable from outside the CPU, captured at
a checkpoint: outcome, named memory regions, ordered events, optional
state hashes, runner metadata. Runner-independent.
[README.md](README.md#what-cellgov-produces-observations)

**Oracle.** The role CellGov's interpreter plays for static
recompilation: the source of ground-truth observations that a static
recompiler, and every faster execution tier, must reproduce. CellGov is set up to use a real PS3 as its reference, and
it also compares with recorded RPCS3 observations.
[README.md](README.md#why-this-matters-for-static-recomp)

**Oracle-mode config.** The RPCS3 configuration (null video and
audio renderers, LLVM PPU and SPU decoders) under which an RPCS3
dump counts as an oracle. The bridge hashes it and refuses dumps
from any other config.
[comparison.md](../architecture/comparison.md#oracle-mode-config-contract)

**Outcome.** How a run ended: `ProcessExit`, `Completed`, `Timeout`
(the `MaxSteps` budget cap), `Fault`, or a checkpoint hit. The first
field convergence compares.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Overlay** (local overlay). Data specific to one operator or
checkout -- key-vault coverage, anything derived from another runner
-- kept under `vfs/.cellgov/` and never in a tracked file.
[lv2/README.md](../reference/lv2/README.md)

**Owner class.** Who writes an archive table and under what
discipline: extracted, generated, curated or attributed. Every table
names exactly one.
[lv2/README.md](../reference/lv2/README.md)

**Past the table.** A hypercall number at or above the entry count of
lv1's hypercall table (`cellgov_ps3_abi::lv1::table::HYPERCALL_TABLE_ENTRIES`).
lv1's `sc` vector answers such a call itself, with the unknown-hypercall
status, and leaves r4 to r10 as they were. CellGov gives this answer only
at a firmware whose lv1 image shows the entry count.
[lv1/README.md](../reference/lv1/README.md#kernel-hypercalls)

**Pending byte.** A divergent byte no `DivergenceClass` covers yet.
Visible in `compare_report.txt` and `cross_runner_summary.json`
(`unclassified_runs`); investigation backlog, not regression.
[README.md](README.md#two-independent-verdicts-convergence-and-byte-parity)

**Per-arm fidelity.** How much real LV2 behaviour each modeled
syscall arm reproduces, tagged per arm in
`cellgov_lv2::request::fidelity` and rendered to `arm.tsv` in the
[LV2 archive](../reference/lv2/README.md). Separate from the routing claim
the null backend makes.
[README.md](README.md#the-null-backend-honest-vs-contaminating-divergence)

**Plug** (irq plug). One of the interrupt inputs that lv1 keeps for
each hardware thread of a logical PPE. `connect_irq_plug_ext`
(hypercall 12) connects an event port or an irq outlet to a plug.
When lv1 raises that port or outlet, it sets the plug's bit in the
thread's interrupt state bitmap and interrupts the thread, or wakes
it from `pause`. [hypervisor.md](../architecture/hypervisor.md)

**Predecoded shadow.** The PPU's per-instruction decode cache over
the main text region, with quickening (idiom rewrites) and
super-pairing (fused two-instruction dispatches).
[execution_units.md](../architecture/execution_units.md#predecoded-instruction-shadow)

**Pre-versioning artifact.** A machine artifact written before the
store carried versions, or by a runner CellGov does not compose for:
it names no identity triple. Absence makes no claim, so it never
reads as a cross-triple mismatch, and a first identity triple
recorded over a pre-versioning history line counts as a move.
[comparison.md](../architecture/comparison.md)

**Provisional read.** A read from a `ReservedZeroReadable` region
(RSX local memory, the SPU-shared range): it returns zero, is
counted, and reaches the trace as a `ReservedRegionRead` record. An
observation never carries provisional bytes; a region over such a
range is refused.
[guest_memory.md](../architecture/guest_memory.md#region-access-modes)

**PRX / SPRX / SELF / PUP.** PS3 binary formats. A PRX is a
relocatable module; an SPRX is its SCE-wrapped (encrypted) form; a
SELF is an SCE-wrapped executable; the PUP is the firmware update
package `cellgov firmware install` unpacks into the VFS.
[workspace.md](../architecture/workspace.md#per-crate-responsibilities)

**Reference cell.** The cell a title's headline row is measured at,
and the one cell the bench sweep requires an anchor for: the reference
firmware times the base install, or the reference firmware alone for a
title shipped inside it. Never chosen per title; a `[[bench.matrix]]`
row may attach an override or a `pending` reason to it but cannot move
it. A title built beside its manifest has none.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Reference firmware.** Firmware 4.93, the one firmware every title is
measured at (`cellgov_boot::manifest::REFERENCE_FIRMWARE`): the
firmware consoles run today and the one the hardware evidence was taken
at. A constant, whatever a title's floor.
[title_harness.md](../architecture/title_harness.md#which-firmware-a-title-is-measured-against)

**Reference profile.** The console profile the committed assertions
are held to, named by the `reference` key of
`tests/micro/console_profiles.toml`. Where a hardware capture exists
under it, that capture is the reference; an emulator answer that
differs from it is a peer and is never copied into CellGov. Captures
under other profiles are peers too.
[README.md](../../README.md#hardware-evidence)

**Region.** One contiguous range of a guest address space with a
label, page-size class, and access mode (`ReadWrite`,
`ReservedZeroReadable`, `ReservedStrict`).
[guest_memory.md](../architecture/guest_memory.md)

**Released id.** An id of the object table that a destruct call
(`destruct_io_irq_outlet`, `destruct_event_receive_port`) gave back.
lv1 frees it at a time CellGov does not know, so CellGov counts it as
neither held nor free and refuses a captured id at or above it. The
released ids are part of the hashed state.
[lv1/README.md](../reference/lv1/README.md)

**Reservation.** The load-reserve / store-conditional state shared
by PPU `lwarx` / `stwcx.` and SPU `MFC_GETLLAR` / `MFC_PUTLLC`: a
per-unit local register plus the committed `ReservationTable`, on
128-byte lines.
[synchronization.md](../architecture/synchronization.md#atomic-reservation-model)

**RPCS3 bridge.** The dump hook patch for RPCS3 plus
`rpcs3_to_observation`, which turns a memory dump taken at
`_sys_process_exit` into an `Observation`. A verification-time
tool; CellGov has no build or runtime dependency on RPCS3.
[comparison.md](../architecture/comparison.md#rpcs3-bridge)

**Runner.** Anything that produces an `Observation`, named by the
runner string in its metadata: `cellgov` and `cellgov-boot` for
CellGov, `rpcs3-interpreter` and `rpcs3-llvm` for the RPCS3 bridge,
`ps3-cex` for the PS3 runner. Observations from different runners are
compared field by field.
[comparison.md](../architecture/comparison.md)

**RSX mirror / consume.** Two manifest flags. `[rsx] mirror = true`
maps RSX local memory and the control block read-write so
put-pointer writes land instead
of tripping `FirstRsxWrite`; `[rsx] consume = true` additionally
runs the FIFO consumer at commit boundaries.
[rsx.md](../architecture/rsx.md#rsx-cpu-side-completion)

**`RUN_IDENTITY` line.** The one machine-readable stderr line a boot
prints naming the identity triple it composed, as `RUN_IDENTITY
{json}`. A parent process (`boot bench`, `dev record-anchors`) reads
the triple its child ran from this line rather than from its own
resolution, so a child that composed something else is caught. A
repeated or malformed line is refused.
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
non-semantic when no guest code reads the byte or acts on it. Raw
divergence is what the tool prints; classification is the human
verdict. [README.md](README.md#semantic-vs-non-semantic-divergence)

**Service thunk.** The lv1 routine that the live 4.93 hypercall table
holds for each number that lv1 sends to a service, such as the memory
calls. It calls the service through CTR, then copies the reply words in
a loop that counts CTR down to 0. So CellGov returns from a call that
runs it with CTR at 0, and from the other calls it answers with CTR at
the address of the number's table entry.
[lv1/README.md](../reference/lv1/README.md#kernel-hypercalls)

**Shared mapping.** A cross-process segment registered as a set of
`(space, base)` views; a committed write through one view fans out
to all. Formed from the guest's own keyed `sys_mmapper` calls.
[guest_memory.md](../architecture/guest_memory.md#per-process-address-spaces)

**State hash.** The per-commit digest of committed memory and sync
state (`sync_state_hash`: mailboxes, signals, reservations, LV2 host
state, RSX state, syscall responses, pending DMA transfers and tag
bits, pending child inits). Every `Lv2State` field folds
into it or is a compile error.
[lv2_host.md](../architecture/lv2_host.md)

**Step.** One scheduler selection plus one `run_until_yield` plus
one commit. Step counts are the unit of anchors, checkpoints, and
divergence localization.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Stepped copy** (stepped slot). In the hypercall census's scan of a
routine whose return point it does not know: a value that an
instruction computes from a copy of that LR, other than an unchanged
copy, such as the LR plus 4. A GPR that holds one is lost, because a
stepped return point is not the return point. A stepped slot is a
stack slot at a constant offset from r1 that can hold a byte of a
stepped copy; a load of any byte of it gives a stepped copy.
[lv1/README.md](../reference/lv1/README.md#kernel-hypercalls)

**Sticky scheduling.** The optional round-robin scheduler reselecting the
previous unit while it holds an lwmutex or after a non-waking
syscall, capped at 64 consecutive sticky yields.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#per-step-pipeline)

**Store entry.** One installed firmware version or one installed
title version (a base or an update) under `vfs/`, described by its
install record, the store's only index. The entries `--fw` and
`--game-ver` select are what a composed boot mounts, and each half
of the identity triple is read from the entry it names.
[title_harness.md](../architecture/title_harness.md#version-selection)

**Title manifest.** The TOML under `title_manifests/<content-id>.toml`
that registers a title: source kind, EBOOT candidates, checkpoint
kind, RSX flags, content blobs. `cellgov_boot::manifest` loads every
manifest into the title registry.
[title_harness.md](../architecture/title_harness.md)

**Trace.** The binary step-by-step execution record (thirteen
`TraceRecord` variants). Used for divergence localization; distinct
from an observation, which is a snapshot at a checkpoint.
[runtime_pipeline.md](../architecture/runtime_pipeline.md#effects-and-trace-records)

**Trampoline** (unresolved-import). The guest-resident OPD the PRX
loader patches into a GOT slot whose NID matched no firmware export;
calling it raises `Lv2Request::UnresolvedImport { nid }`, a named
diagnostic instead of a jump into junk.
[boot.md](../architecture/boot.md#boot-pipeline)

**VFS.** The CellGov-owned PS3 filesystem layout under `vfs/`
(`dev_flash` for firmware, `dev_hdd0` for installed titles,
`dev_bdvd` for disc images), populated by the install commands.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Witness.** A named counter in a title's anchor with a class:
`exact` (any movement is a finding), `at-least` (a floor), `absent`
(the boot does not reach this path), or `informational`.
[title_harness.md](../architecture/title_harness.md#title-anchors-and-witnesses)

**Zoom.** The bounded-window full-state stream (`PpuStateFull`, or an
SPU's `SpuStateFull` with its `SpuRegisters`) and the
`cellgov diff zoom` lookup that names which fingerprint fields differ
at a step `diverge` flagged.
[comparison.md](../architecture/comparison.md#per-step-divergence-localization)
