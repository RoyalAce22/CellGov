# Concepts

The vocabulary you need to read the rest of CellGov's docs without
being surprised by contradictions. Read this before
[the title matrix](../reference/titles/README.md) or [architecture/](../architecture/README.md).
For a term-by-term lookup, see the [glossary](glossary.md); this page
is the narrative.

Six ideas. Thirty minutes.

## What CellGov produces: observations

CellGov runs PS3 PPU and SPU code deterministically. Its oracle does
not render, play audio, or execute at real-time speed. What it produces
is a structured record of everything the guest did that is
observable to anyone outside the CPU: memory writes, syscall
arguments and returns, register state at chosen stopping points,
the ordered stream of kernel events.

That record is an **observation**. Observations are typed, JSON-
serialisable, and independent of which runtime produced them.
CellGov emits observations. RPCS3 (via a patched TTY dump hook and
the `rpcs3_to_observation` bridge) emits observations. A future
static recompiler can emit observations. Anything that can be
compared against a PS3 can be described as an observation.

Observations are not traces. A trace is the full step-by-step
execution history; an observation is a snapshot at a chosen
stopping point plus the ordered stream of events that led there.
Traces are used for divergence localization; observations are used
for cross-implementation agreement.

## Checkpoints: where an observation stops

A PS3 game runs forever from CellGov's perspective: there is no
natural "done" for an interpreter. Observations stop at a
**checkpoint** -- a deterministic event CellGov recognises as a
useful capture point.

Different titles need different checkpoints. A title that calls
`sys_process_exit` during its startup-probe stage has a natural
stopping point at the exit call. A title that proceeds into
rendering has no exit; it stops at its first write to the RSX
command register, which is the earliest point that is both
deterministic and post-boot-useful.

The checkpoint kinds:

- **`ProcessExit`** -- the guest called `sys_process_exit`. Used
  for titles that reach a natural shutdown during the captured
  window.
- **`FirstRsxWrite`** -- the first PPU write to the RSX region or to
  the RSX control register put-pointer in the context window, typically
  inside `_cellGcmInitBody`. Used for titles that proceed past
  init into an RSX command stream.
- **`PcReached`** -- a specific PC address. Exists for
  manifest-driven frontier exploration, not for the default
  compatibility matrix.

The `[rsx] mirror = true` manifest flag changes what "past
FirstRsxWrite" means for a title by mapping the RSX region and the
control block read/write so the put-pointer write lands instead of
tripping the checkpoint.

A title that exits its budget cap without hitting any of the above
has no checkpoint observation; cross-runner comparison for it waits
on boot advancement to a deterministic stopping point. Reaching a
checkpoint and CONVERGING with RPCS3 at it are separate questions;
convergence is addressed in the sections below.

The point of a checkpoint is: at this specific deterministic event,
capture the observable state, stop the run, emit the observation.
Two runs of the same title to the same checkpoint produce
byte-identical observations. That is the determinism anchor.

## The null backend: honest vs contaminating divergence

CellGov's central claim is fidelity: every observable the
guest sees should match what a real PS3 would produce. Not
every syscall a loaded PRX exercises is modeled. CellGov's
policy for the unmodeled gap is the **null backend**: every
syscall a loaded PRX makes that CellGov has not modeled
returns an ABI-honest, per-syscall, traced "not implemented"
response (typically `CELL_ENOSYS` for routes without a
specific contract, `CELL_EINVAL` where the syscall's own LV2
contract names that for an unknown-input arm, etc.). Never a
blanket `CELL_OK`, never a fabricated success the guest then
consumes as truth.

That policy splits cross-runner divergence into two named
kinds:

- **Honest divergence.** CellGov faithfully reports "not
  modeled" via the null backend on a path it has not
  implemented. The report is traced and the gap is named.
  What RPCS3 answers on that path splits the case into two
  sub-kinds:
  - **Divergent honest gap.** RPCS3 delivers a real result
    where CellGov returns the not-implemented response.
    This is an implementation target: model the syscall and
    the gap closes.
  - **Convergent honest gap.** CellGov targets the console,
    and on this path its not-implemented response already
    agrees with RPCS3 -- because RPCS3 diverges from
    hardware the same way (both ignore the same flag bits,
    both reject the same input shape with the same errno,
    etc.). The agreement is a coincidence of two gaps, not
    a match CellGov aimed for, and the console may do
    something neither runner does. The diagnostic fires as
    a verbose log; the guest is never handed a fabricated
    success. Not an implementation target, because the
    comparison surfaces nothing to chase; the diagnostic
    can downgrade to a one-line note when a classifier
    emerges.
- **Contaminating divergence.** CellGov returns a result
  it did not compute -- a fabricated success the guest
  consumes as truth, after which downstream behavior is
  wrong in a way CellGov cannot detect. This is the failure
  mode the null backend exists to make impossible: every
  unmodeled syscall returns an honest "not implemented"
  response, so no contaminating divergence can arise.

The criterion is two claims with different evidence
standards:

- **Routing layer** -- no syscall reaches the guest through a
  default arm. Unmodeled syscalls get an ABI-honest,
  per-syscall, traced "not implemented" response. Enforced by
  the dispatcher's structure, uniformly.
- **Per-arm fidelity** -- how much real LV2 behavior each
  modeled arm reproduces. A per-arm property, checkable arm by
  arm: the map is code (`cellgov_lv2::request::fidelity`)
  rendered to `arm.tsv` in the [LV2 archive](../reference/lv2/README.md),
  and arms tagged `abi-only` return plausible values without
  backing state -- the first suspects in any divergence
  investigation.

A divergence from RPCS3 is therefore an implementation
target the oracle named, not a failure of the oracle. The
matrix's `No` verdicts are the worklist; the criterion
the matrix enforces is that none of those `No`s are
fabrications.

## Cross-runner comparison

CellGov is one implementation of "what should the PS3 have done."
RPCS3 is another. They execute different code, use different
memory layouts, wake threads in different orders. When both run
the same ELF to the same checkpoint and their observations agree,
that is **cross-runner agreement**: the same program-level answer
derived by two independent paths.

The comparison tool (`cellgov diff observations`) walks
both observations field by field. Any difference in outcome,
memory bytes, or event sequence produces a `DIVERGE` line naming
the first divergent field. If every field matches exactly, the
tool prints `MATCH`.

A real console is a third runner, and where it has answered, the one
the other two are held to. A **hardware capture** is a console's answer to one microtest,
committed under `tests/micro/<subsystem>/<name>/ps3/<profile>/` with its
provenance. Its `<profile>` is a **console profile**: a named hardware
class (board family, kernel, system software, custom firmware), never
one machine. The **reference profile** is the one the committed
assertions are held to. Hardware evidence covers exactly the tracked
profiles and nothing broader; the
[README](../../README.md#hardware-evidence) states the claim and the
current profile once.

`MATCH` is strong evidence that CellGov's model is correct for the
code path the title exercised up to that checkpoint. `DIVERGE` is
the starting point for investigation -- not a conclusion.
[McKeeman1998 p:100 s:Differential Testing] A differing result
between comparable systems is a candidate for a bug-exposing test,
not yet a verdict.

### Three committed reference trees

Comparison needs something to compare against, and the three trees
that hold it answer different questions.

A **hardware capture** is a retail console's answer for one
microtest, under `tests/micro/<subsystem>/<name>/ps3/<profile>/` beside the
microtest itself. Where one exists under the reference profile, it is
the reference the other two runners are held to.

A **scenario observation** is RPCS3's answer for one synthetic
scenario, under `tests/scenario_observations/<scenario>/`. Each
scenario is recorded once per RPCS3 decoder, so two independent
answers can be checked against each other before either is trusted.
The tree's `README.md` carries the capture procedure.

A **boot anchor** is CellGov's own witness set for one cell -- one
real title at one firmware version and one game version -- under
`tests/fixtures/<content-id>/cellgov/anchors/`. It records the step
count, outcome, and named counters a boot must reproduce.
`boot bench` gates a run against the anchor of the cell it composed;
`dev record-anchors` writes it.

## Semantic vs non-semantic divergence

This is the section the rest of the docs are read through. Skip it
and the compatibility matrix will look self-contradictory.

Two independent PS3 implementations can produce byte-different
observations without disagreeing about what the program did. The
bytes differ; the program behaviour does not.
[McKeeman1998 p:101 s:Differential Testing] The results of two tested
programs may differ and still both be correct where the value is
unspecified or implementation-defined.

- The ELF-in-memory layout includes metadata bytes the guest never
  reads.
- SELF reconstruction (decrypting the signed-encrypted PS3
  executable format into a regular ELF) can land zero-initialised
  bytes in header slots CellGov does not populate but RPCS3 does.

None of those differences change what the guest CPU observes when
it executes. But the byte-level compare tool does not know that;
it reports `DIVERGE` because bytes differ.

Distinguishing between these two layers is the entire point of
this section:

- **Raw divergence** (what the tool prints): bytes differ. Layer:
  byte-for-byte equality. Vocabulary: `DIVERGE at byte 0x17`,
  `MATCH`.
- **Classified divergence** (what a human decides after looking):
  each byte difference is either **semantic** (the program would
  behave differently on a real PS3) or **non-semantic** (the byte
  lives in an address no guest code reads, or encodes metadata the
  guest doesn't act on). Layer: behaviour equivalence. Vocabulary:
  `equivalent (N non-semantic)`, `DIVERGE semantic at ...`.

## Two independent verdicts: Convergence and Byte parity

A single "pass/fail" verdict conflates two independent questions a
matrix reader actually asks. CellGov's matrix renders them in
separate columns:

- **Convergence**: did CellGov reach the same architectural state
  as RPCS3? Same outcome, same captured regions, same step count
  within tolerance. `Yes` or `No (<reason>)`.
- **Byte parity**: at that state, are the captured memory regions
  byte-identical (modulo classified non-semantic divergences)?
  Defined only when convergence is `Yes`.

A title can converge and still carry classifier backlog: that is a
successful boot with investigation outstanding, not a failure.
A title can fail to converge regardless of byte parity: byte
parity is undefined because the runners never reached comparable
architectural state. Both columns render side by side.

A `No` convergence row from an honest divergence (the null
backend reported not-implemented at one or more syscalls and
the title's boot path consumed the not-implemented response)
is **the oracle working as designed**: the matrix is naming
which syscalls or which firmware paths are the next
implementation target, not flagging a broken title. A `No`
that would indicate contamination (a fabricated success the
guest consumed as truth) cannot arise under the null backend
-- that is the invariant the policy enforces. The matrix is a
frontier map of the unimplemented syscall surface, not a
pass/fail scoreboard.

Byte-parity vocabulary (only meaningful when convergence is `Yes`):

- `equivalent` -- zero divergent bytes.
- `N non-semantic` -- every divergent byte classifies into a
  structurally-grounded class (ELF header reconstruction, GOT
  slot layout, etc.). The bytes differ but the guest cannot tell.
- `M non-semantic + N pending` -- some bytes classified, some
  awaiting a new structurally-grounded class. The pending bytes
  are visible in `compare_report.txt` and `cross_runner_summary.
json` (`unclassified_runs`). The verdict moves to `equivalent`
  only when a new `DivergenceClass` lands that covers the bytes;
  investigation continues in `NOTES.md`.
- `--` -- byte parity is undefined because convergence is `No`.

Convergence-failure reasons render inline in the matrix:

- `No (outcome: <a> vs <b>)` -- different terminal outcomes
  (Fault, Completed, Timeout, ...).
- `No (region count: <a> vs <b>)` -- different number of captured
  regions.
- `No (region[i] identity: ...)` -- region at index `i` differs by
  name or address.
- `No (region[i] <name> length: <a> vs <b>)` -- same identity,
  different byte length.
- `No (same-runner step mismatch on <runner>: <a> vs <b>)` --
  determinism failure: a single runner produced different step
  counts across reruns.
- `No (step count: <a> vs <b> (tolerance T))` -- cross-runner
  step delta beyond tolerance.

### Worked example: what a converged row would look like

The numbers below are illustrative; the live verdicts are in
[the title matrix](../reference/titles/README.md). A converged row's cross-runner fixture
records, for instance:

```
Convergence: Yes
Byte parity: 599 non-semantic + 125 pending
```

Convergence holds: both runners reach the manifest checkpoint
with the same outcome, same captured regions, same step count.

The 599 non-semantic bytes would include addresses like the
low byte of `e_ehsize` (CellGov `0x00`, RPCS3 `0x40`) -- in
the loaded ELF header, which the guest never reads during
execution; classifier rule `ElfHeader` covers it because the
range is derivable from the title's own PHDR table.

The 125 pending bytes would be byte-level divergences the
classifier has no general rule for yet. They would be
enumerated in the fixture with their locator and the
cellgov-side / rpcs3-side bytes; hypotheses about their
source would live in `NOTES.md`. The verdict moves to
`equivalent` (no pending) only when a new structurally-grounded
`DivergenceClass` lands that covers them.

## Why this matters for static recomp

CellGov is the deterministic oracle for the static recompilation of
PS3 games to native binaries. A static recompiler reads the oracle's
observations as ground truth and produces a native binary whose
execution, fed the same inputs, would produce the same observations.
The interpreter is the reference that a recompiler and every faster
execution tier are checked against, and CellGov is set up to use a
real PS3 as its own reference.

The recompiler must distinguish:

- **Semantic bytes** -- memory the program reads and acts on. The
  recompiler MUST preserve these or its output is wrong.
- **Non-semantic bytes** -- memory the program never reads, or
  metadata the program does not act on. The recompiler MAY
  represent these differently (or not at all) because its output
  is a native binary, not a PS3 memory image.

If CellGov said only `pass` for every title, the recompiler would
have no way to tell the two categories apart: every byte would
look semantically required. If CellGov said `fail` without further
classification, every title would look broken. The Convergence +
Byte parity split plus the per-byte classification narrative
gives the recompiler (and the reader) exactly the information
needed: did the runners reach the same state, and at that state,
which bytes must be faithful and which are observation-format
accidents.

The vocabulary is not just docs hygiene. It is the interface
contract between CellGov's oracle and whatever consumes its
observations: a static recompiler, an interactive debugger, or any
other tool that compares against them. A
hand-written reimplementation of a specific title is never one.
