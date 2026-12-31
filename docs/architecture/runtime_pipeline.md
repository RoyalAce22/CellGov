# Runtime pipeline

The runtime drives every execution unit through one per-step commit
loop. Each step the unit emits effects; the runtime commits them and
records trace records. Steps 4-5 of the loop are atomic: a fault
discards the whole batch, and the rest of the system sees nothing the
unit tried to do.

## Per-step pipeline

`Runtime::step` and `Runtime::commit_step` together implement an
eight-step deterministic loop:

1. Select a runnable unit via the configured `Scheduler`.
2. Grant the unit the per-step `Budget`.
3. Run the unit until it yields (one `ExecutionUnit::run_until_yield`).
4. Validate every effect against the registry and memory in one
   pass, staging `SharedWriteIntent` payloads into a
   `StagingMemory` buffer. A validation failure clears the staging
   buffer and rejects the whole batch.
5. Drain the staging buffer to guest memory atomically, then apply
   the remaining per-effect updates (mailboxes, signals, DMA
   enqueue, reservations, wakes, block transitions, RSX flip
   requests) in emission order.
6. If the batch stores to the area of a physical SPU (its local store
   or its registers), or takes a message of its outbound mailbox with a
   load, or if the yield reason was `Syscall`, fire the events due by the
   commit's tick. Then give the stores and that load to the SPU, and
   dispatch the unit's syscall through `Lv2Host`, or its hypercall
   through CellGov's hypervisor in `cellgov_lv1`. While a runnable
   unit's clock is before the commit's tick, the runtime keeps the
   hypercall, and also the device lines and SPU interrupts of the step,
   as events of that tick.
7. Advance the commit epoch, then fire the due events in the order that
   the **Event order** invariant gives. Settle a finished unit, and run
   the RSX FIFO advance pass.
8. Emit the batch's commit trace records and notify the scheduler
   of the yield with whether other units woke and whether the
   source still holds an lwmutex.

The loop with its fault and fast-path exits:

```mermaid
flowchart TD
  sel["1. scheduler selects a runnable unit"] --> allb{"every unit Blocked?"}
  allb -->|"yes, a wake source is pending"| warp["time-warp to the tick of the next event and fire the due events in order"] --> sel
  allb -->|"yes, none pending"| stall["StepError::AllBlocked"]
  allb -->|no| budget["2. grant Budget"] --> run["3. run_until_yield, effects into the Vec"]
  run --> fault{"fault?"}
  fault -->|yes| discard["batch discarded: snapshot restored, unit Faulted"] --> sel
  fault -->|no| triv{"trivial step? (no effects, no syscall, no DMA, no timer wake, no RSX work, no segment, display or storage event due, no kept input or mask value, no device action due, unit is no SPU with a problem-state window)"}
  triv -->|yes| fast["advance epoch + notify_yielded only"] --> sel
  triv -->|no| val["4. validate effects, stage SharedWriteIntent"]
  val -->|rejected| discard
  val -->|ok| drain["5. drain staging atomically, apply effects in emission order"]
  drain --> sc{"store to an SPU's area, load of its mailbox, or yield reason Syscall?"}
  sc -->|yes| lv2["6. fire due events; stores and that load reach the SPU; Lv2Host dispatch of a syscall; hypervisor dispatch of a hypercall, or keep it"] --> epoch
  sc -->|no| epoch["7. advance epoch; fire due events in order: DMA completions, external interrupts, look for a segment command, timer wakes; settle finished unit; RSX advance"]
  epoch --> rec["8. emit commit records, notify scheduler"] --> sel
```

Each unit keeps its own guest clock. A step starts at the unit's
clock, and step 3 (`Runtime::step`) advances that clock by the unit's
consumed cost; `commit_step` only advances the epoch. A unit that
parks resumes at the tick that woke it, and no clock runs backwards.

*Why:* the PPE and the SPEs run at the same time on the console. One
clock that adds every unit's cost would give each of N busy units 1/N
of its console progress per guest millisecond.

## Invariants

- **Effects only.** A unit publishes guest-visible state only as
  `Effect` packets in its batch. The runtime itself lands writes that
  belong to no unit's step (a DMA completion, a step of a program
  segment request, a display event, a storage completion, the RSX advance
  pass) as host writes, and traces each one. It shows the local store
  and the registers of an SPU in the SPU's problem-state window the
  same way.
- **Batch atomicity.** Steps 4-5 are atomic. A fault, or a validation
  rejection in step 4, discards the whole batch: the unit faults and
  the rest of the system sees nothing it tried to do. A refused batch
  dispatches no system call, fires no due event, lands no transfer and
  advances no RSX work.
- **Fault rollback.** A unit that faults with nothing retired restores
  the architectural state it took at step entry and reports zero
  consumed cost. The exception is a PPU `lmw`, `lswi` or `lswx`,
  which keeps the registers it loaded before the fault, as on PS3. A
  PPU instruction that faults after earlier
  instructions of its batch retired ends the batch as an exhausted
  budget does: the retired instructions commit, and the next batch
  runs the faulting instruction first.
- **Deterministic unit selection.** The scheduler is a pure function
  of its own state and the registry. The default `LowestClockScheduler`
  runs the runnable unit with the lowest clock, a tie to the lower id.
  So no unit runs ahead of the slowest runnable one by more than one
  step, and the order stays a function of guest state.
- **Event order.** A DMA completion or a timer deadline is stamped with
  its issuer's clock. It fires once no runnable unit's clock is below
  its tick, in tick order, and a unit it wakes resumes at its tick. So
  the event applies before any step that starts at or after its tick,
  and after every step that starts before it. The events of one tick
  fire in this order, after the actions that a device ends at that
  tick, such as an audio transfer:
  1. the SPU steps, SPU interrupts and device lines that waited for a
     runnable clock;
  2. the DMA completions;
  3. the external interrupts: the step of a program segment request,
     then the end of a flip timer or the display event, then the
     completion of a disk request, or else of a Blu-ray drive command;
  4. the timer wakes, after every event of item 3 at that tick;
  5. the hypercalls that waited for a runnable clock.

  Before the timer wakes, the runtime looks for the next segment command
  of an SPE that waits for one, because a transfer or a sector can queue
  it. lv1 drains its external interrupts before it tests the
  decrementer. CellGov chose the other parts of the order.
- **Stores to an SPU's area.** A store to the area of a physical SPU,
  or a load that takes a message of its outbound mailbox, takes effect
  after every event that the commit fires up to its own tick, that tick
  included, as a system call does. If such an event stops the run, the
  access reaches no SPU and the runtime dispatches no call.
- **Liveness is visible.** When every unit is `Blocked`, the runtime
  warps time to the next pending wake source. It returns
  `StepError::AllBlocked` when no wake source remains, or when only
  the display event remains, it wakes no unit and no GPU flip can
  still complete, and
  `StepError::NoRunnableUnit` when no unit can wake at all.

## Where the mechanics live

The doc comments own the mechanics of each stage:

| Concern | Start reading |
| --- | --- |
| The commit contract and DMA enqueue checks | `cellgov_core::commit` |
| One commit, the fast path and channel-stall parks | `cellgov_core::runtime::commit_step` |
| Selection and the all-blocked time warp | `cellgov_core::scheduler`, `cellgov_core::runtime::step` |
| Event firing by unit clock | `cellgov_core::runtime::unit_clocks` |
| Timer wakes and their kinds | `cellgov_core::timer_queue`, `cellgov_core::runtime::timer` |
| DMA completion and MFC exceptions | `cellgov_core::runtime::dma`, `cellgov_core::runtime::mfc_exception` |
| A transfer into the SPU thread window | `cellgov_core::runtime::spu_window`, `cellgov_dma::window` |
| The MFC command queue, ordering and tag groups | `cellgov_dma::queue`, `cellgov_dma::command` |
| The event that ends a channel stall | `cellgov_exec::ChannelStall` |
| SPU thread stop as an LV2 request | `cellgov_core::runtime::spu_thread_stop` |

## Effects and trace records

The guest-visible operations a unit can emit are the variants of
`cellgov_effects::Effect`; each variant's doc comment says what the
commit does with it.

The trace record variants in `cellgov_trace::TraceRecord`:

- one header, `RunIdentity`, written first and never repeated.
  It contains the format version plus a fingerprint of each half
  of the identity triple the run was composed from and one of
  the boot overrides it applied. So a comparison across two
  differently-composed runs is visible from the stream alone. It
  is the one record the level filter does not gate. The writer
  refuses it anywhere but the front of an empty stream -- a
  header a reader would not find is worse than none, because
  absence is treated as a run that made no claim;
- `StateHashScheme`, written directly after the header: the scheme
  ids of the stream's `PpuStateHash` records, of its
  `StateHashCheckpoint` records and of its `SpuStateHash` records.
  So two captures of two schemes compare as a scheme mismatch. A
  stream without it is treated as the FNV-1a PPU scheme and the first
  checkpoint scheme;
- decision-level: `UnitScheduled`, `StepCompleted`,
  `CommitApplied`, `StateHashCheckpoint`, `EffectEmitted`,
  `UnitBlocked`, `UnitWoken`, `UnitStopped` (the status and
  resume address of a unit its own instruction stopped);
- per-step variants for the divergence trace: `PpuStateHash`,
  `PpuStateFull`, and for an SPU `SpuStateHash`, `SpuStateFull`,
  `SpuRegisters`;
- `Barrier` (unit, address, kind), one per barrier instruction a
  unit retired, in retirement order;
- one diagnostic side-channel for host-side invariant breaks:
  `HostInvariantBreak`;
- `SyscallEntered`, emitted before `Lv2Host::dispatch` runs, and
  its counterpart `SyscallReturned` (caller, `r3` value, guest
  time). `SyscallReturned` is emitted when the value is stored for
  the caller -- same commit for an immediate return, wake time
  for a blocked call -- so a wrong errno is readable from the
  stream without a re-run;
- `HypercallEntered` (unit, number, arguments, pc, PPE thread,
  disposition, guest time), emitted before CellGov's hypervisor
  answers, and its counterpart `HypercallReturned` (unit, status,
  output registers, whether no per-number cost timed the call, guest
  time), emitted when the runtime stores the answer for the unit's
  next step;
- `HypervisorConsole` (unit, console id, bytes), one per send to
  CellGov's logical console;
- one locator for reads of the reserved-zero RSX / SPU ranges,
  `ReservedRegionRead` (unit, step, address, length, hits). It is
  drained after every step and commit so the replay comparison
  can find a zero the guest saw from a provisional region;
- `HostWrite` (mechanism, space, address, length, reservations
  cleared), one per write the runtime itself lands in guest
  memory. Those writes have no `UnitId`, so the mechanism takes
  the place of the `UnitId`;
- `UnsyncedCodeFetch` (unit, address, space, line, writer, store
  step, sequence steps, patch class), one per fetch from a
  stored-to code line before the instruction-modification sequence
  completed for that unit; see
  [synchronization](synchronization.md);
- `InterruptDelivered` (unit, vector, SRR0, SRR1, PPE hardware
  thread, guest time), one per step that ends with a PPU thread taking
  a PPE interrupt at its vector. Only a thread with supervisor
  registers takes one.

### Trace gating

`RuntimeMode` gates trace emission. The per-call
`ExecutionContext::trace_per_step` flag gates the per-step hash
records and the `Barrier` records.

| `RuntimeMode` | Overhead paid | Sets `trace_per_step` |
| --- | --- | --- |
| `FaultDriven` | no trace overhead | no |
| `DeterminismCheck` | state-hash overhead at commit boundaries | yes |
| `FullTrace` | both: trace overhead, and state-hash overhead at commit boundaries | yes |

Only `FaultDriven` lets a trivial step skip steps 4-8. The skip changes
no observable output, because that mode records no per-step trace.

### Per-step state hashes

When `trace_per_step` is set, a PPU emits one `PpuStateHash` per
retired instruction: step, pc and a 64-bit Multilinear-128 hash of
GPR + LR + CTR + XER + CR + reservation + FPSCR + VRSAVE + FPR + VR +
VSCR + supervisor digest (`cellgov_ppu::multilinear`). An SPU emits
one `SpuStateHash` per retired instruction: unit, step, pc and the
same hash of the registers, FPSCR, LSLR, IE, SRR0 and reservation
(`cellgov_spu::multilinear`). A run holds several SPUs, so the SPU
record names its unit and `step` is that unit's own retirement
counter.

The fingerprint input set is one field list per processor,
`cellgov_exec::PpuFingerprint` and `cellgov_exec::SpuFingerprint`. The
hash, the full-state snapshot of the zoom window and the zoom diff
walker share it, so a hash divergence always identifies a field in
the zoom diff. A yield retiring N instructions emits N records, one
per PC, at any `Budget` size.

Neither hash enters `sync_state_hash`, which covers committed sync
state only. A register divergence shows in the per-step records. The
commit checkpoints see it once a store or an effect carries it out of
the unit.

### Per-step coverage caveat

Both per-step instruments cover only the fingerprint input set.
The PC and the time base are outside it. A time-base divergence
surfaces only once an `mftb` lands the value in a register the set
holds, so the step `diverge` reports can sit downstream of the step
where the time base first differed.

Widening the covered set requires the digest to become
incrementally maintained state to stay affordable.
