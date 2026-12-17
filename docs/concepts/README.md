# Concepts

The vocabulary you need to read the rest of CellGov's docs without
being surprised by contradictions. Read this before
[the title matrix](../reference/titles/README.md) or [architecture/](../architecture/README.md).
Each section defines one idea, says why it matters, and links the
architecture document that owns the mechanism. For a term-by-term
lookup, see the [glossary](glossary.md).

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

A bare `pass` would make every byte look semantically required, and a
bare `fail` would make every title look broken. The vocabulary below
(two verdicts, plus a classification of every differing byte) tells
the recompiler whether the runners reached the same state and, at that
state, which bytes must be faithful. It is the interface contract
between CellGov's oracle and whatever consumes its observations: a
static recompiler, an interactive debugger, or any other tool that
compares against them. A hand-written
reimplementation of a specific title is never one.

## What CellGov produces: observations

CellGov runs PS3 PPU and SPU code deterministically. Its oracle does
not render, play audio, or execute at real-time speed. What it
produces is a structured record of everything the guest did that is
observable to anyone outside the CPU: memory writes, syscall
arguments and returns, register state at chosen stopping points,
the ordered stream of kernel events.

That record is an **observation**. Observations are typed, JSON-
serialisable, and independent of which runtime produced them.
CellGov, RPCS3 (through a patched dump hook and the
`rpcs3_to_observation` bridge), a real console, and a static
recompiler can each emit one. Anything that can be compared
against a PS3 can be described as an observation. The fields and the
bridges are in [comparison.md](../architecture/comparison.md).

Observations are not traces. A trace is the full step-by-step
execution history; an observation is a snapshot at a chosen
stopping point plus the ordered stream of events that led there.
Traces are used for divergence localization; observations are used
for cross-implementation agreement.

## Checkpoints: where an observation stops

A PS3 game runs forever from CellGov's perspective: there is no
natural "done" for an interpreter. Observations stop at a
**checkpoint** -- a deterministic event CellGov recognises as a
useful capture point. The checkpoint kinds:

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

A title's manifest picks its kind, and its `[rsx]` flags can move
past `FirstRsxWrite`; see
[title_harness.md](../architecture/title_harness.md). A title that
exhausts its budget cap without a checkpoint has no checkpoint
observation to compare. Reaching a checkpoint and converging with
another runner at it are separate questions.

Two runs of the same title to the same checkpoint produce
byte-identical observations. That is the determinism anchor.

## The null backend: honest vs contaminating divergence

CellGov's central claim is fidelity: every observable the guest sees
should match what a real PS3 would produce. Not every syscall a
loaded PRX makes is modeled. For that gap the policy is the **null
backend**: an unmodeled syscall returns an ABI-honest, per-syscall,
traced "not implemented" response. It never returns a blanket
`CELL_OK` or a fabricated success the guest then consumes as truth.
The dispatch rule, the errno each refusal returns and the per-arm
fidelity map are in
[lv2_host.md](../architecture/lv2_host.md#null-backend-for-unmodeled-syscalls).

That policy splits cross-runner divergence into two named kinds:

- **Honest divergence.** CellGov reports "not modeled" through the
  null backend on a path it has not implemented, and the gap is
  named. What RPCS3 answers on that path splits it in two:
  - **Divergent honest gap.** RPCS3 delivers a real result where
    CellGov returns the not-implemented response. This is an
    implementation target: model the syscall and the gap closes.
  - **Convergent honest gap.** The not-implemented response already
    agrees with RPCS3, because RPCS3 diverges from hardware the same
    way. The agreement is a coincidence of two gaps, not a match
    CellGov aimed for, and the console may do something neither
    runner does. It is not an implementation target, because the
    comparison surfaces nothing to chase.
- **Contaminating divergence.** CellGov returns a result it did not
  compute, and downstream behaviour goes wrong in a way CellGov
  cannot detect. The null backend exists to make this impossible.

A divergence from RPCS3 is therefore an implementation target the
oracle named, not a failure of the oracle. The matrix's `No` verdicts
are the worklist, and none of them is a fabrication. Arms tagged
`abi-only` in the fidelity map return plausible values without
backing state, so they are the first suspects in any divergence
investigation.

## Cross-runner comparison

CellGov is one implementation of "what should the PS3 have done."
RPCS3 is another. They execute different code, use different
memory layouts, wake threads in different orders. When both run
the same ELF to the same checkpoint and their observations agree,
that is **cross-runner agreement**: the same program-level answer
derived by two independent paths.

`cellgov diff observations` walks both observations field by field.
Any difference in outcome, memory bytes, or event sequence produces a
`DIVERGE` line naming the first divergent field; if every field
matches, it prints `MATCH`.

A real console is a third runner, and where it has answered, the one
the other two are held to. CellGov is set up to use a real PS3 as its
reference; [Hardware evidence](#hardware-evidence) says what that
evidence covers.

`MATCH` is strong evidence that CellGov's model is correct for the
code path the title exercised up to that checkpoint. `DIVERGE` is
the starting point for investigation -- not a conclusion.
[McKeeman1998 p:100 s:Differential Testing] A differing result
between comparable systems is a candidate for a bug-exposing test,
not yet a verdict.

### Hardware evidence

A **hardware capture** is a console's answer to one microtest,
committed under `tests/micro/<subsystem>/<name>/ps3/<profile>/` (for
one case of a family, `ps3/<profile>/<case ID>/` in the family
directory) with its provenance. The provenance records which console
answered; the claim that rests on a capture is narrow:

- **A profile names a hardware class.** A capture's `<profile>` is a **console
  profile** from
  [tests/micro/console_profiles.toml](../../tests/micro/console_profiles.toml):
  a named hardware class (board family, kernel, system software,
  custom firmware and Cobra version), never one machine. The PS3
  runner never reads a unit identifier, so it cannot pin one machine.
  The **reference profile** is the one the committed assertions are
  held to.
- **Every capture names its profile.** Captures under different
  profiles are not assumed comparable.
- **A new profile widens the evidence by its class and no further.**
  CellGov makes no claim about consoles, system software versions,
  console generations, NAND consoles, DEX kernels or custom firmwares
  that no profile covers.
- **Off-profile results carry no hardware evidence.** CellGov composes
  any installed firmware with any title. A result on a firmware no
  profile runs, or on a title nobody ran on a profiled console, has no
  hardware evidence behind it.
- **No console identifiers.** A console's identifying values (IDPS,
  PSID, MAC address, CID, board ids, root keys, flash and EEPROM
  dumps) are private. They appear nowhere in the repository, and a
  profile has no field for them.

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
unspecified or implementation-defined. For example, the ELF image in
memory holds metadata bytes the guest never reads, and SELF
reconstruction can leave zeroed header slots that RPCS3 fills.

The compare tool cannot tell these apart, so there are two layers:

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
  as RPCS3? Same outcome, same captured regions, same step count.
  `Yes` or `No (<reason>)`.
- **Byte parity**: at that state, are the captured memory regions
  byte-identical (modulo classified non-semantic divergences)?
  Defined only when convergence is `Yes`.

A title can converge and still carry classifier backlog: a successful
boot with investigation outstanding, not a failure. A title that does
not converge has no byte parity, because the runners never reached
comparable state. A `No` that comes from an honest divergence is the
oracle working as designed: it names the next implementation target.
The matrix is a frontier map of the unimplemented syscall surface,
not a pass/fail scoreboard.

The reasons a `No` can carry, and the byte-parity values (`equivalent`,
`N non-semantic`, `M non-semantic + N pending`,
`M non-semantic + I identity + N pending`, `--`), are the
`ConvergenceFailure` and `ByteParity` types in
[cellgov_compare's summary module](../../crates/cellgov_compare/src/summary.rs).
Pending bytes wait for a new structurally grounded `DivergenceClass`;
until one lands they are listed in the fixture and investigated in its
`NOTES.md`.

### Worked example: what a converged row would look like

The numbers are illustrative; the live verdicts are in
[the title matrix](../reference/titles/README.md).

```
Convergence: Yes
Byte parity: 599 non-semantic + 125 pending
```

Both runners reached the checkpoint with the same outcome, regions
and step count. The 599 non-semantic bytes include the low byte of
`e_ehsize` in the loaded ELF header (CellGov `0x00`, RPCS3 `0x40`),
which the guest never reads; the `ElfHeader` class covers it because
the range follows from the title's own program headers. The 125
pending bytes have no class yet, so the verdict is not `equivalent`.
