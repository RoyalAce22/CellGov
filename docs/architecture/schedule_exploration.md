# Schedule exploration

`cellgov_explore` enumerates legal alternate schedules without
modifying the runtime, and classifies each outcome as
`ScheduleStable`, `ScheduleSensitive`, or `Inconclusive`. Two searches
reach that verdict, both forcing their choices through a
`PrescribedScheduler` within configurable `max_schedules` and
`max_steps_per_run` bounds. `max_schedules` bounds equivalence
classes.

```mermaid
flowchart TD
  run["run an execution to a maximal sequence"] --> races["build happens-before, take the races"]
  races --> owe["per race: record the reversing sequence in the wakeup tree at the earlier event's prefix"]
  owe --> back["retire the branch just explored, add its unit to that prefix's sleep set"]
  back --> next{"any prefix still owes a branch?"}
  next -->|yes| run
  next -->|no| hash["compare the observable hashes: multi-space committed memory folded with each SPU's local store (plus named regions under explore_with_regions)"]
  hash --> cls{"across the classes explored"}
  cls -->|all identical| stable["ScheduleStable"]
  cls -->|two differ| sens["ScheduleSensitive"]
  cls -->|"a bound, a refusal, a fault, or a baseline that committed nothing"| inc["Inconclusive"]
```

## The two searches

The optimal search runs one execution per equivalence class. It runs
an execution to a maximal sequence and reads its races. For each race
it records the sequence that reaches the reversed order in a wakeup
tree, at the prefix before the earlier event. The next execution takes
the least branch that tree contains. This is the search behind
`explore`, `explore_window` and `explore_with_regions`.

A sleep set contains the units already explored from a prefix, so none
is explored twice. The wakeup tree keeps that sleep set from blocking:
it contains enough of an owed sequence to reach the state the race
asked for.

The backtrack-set search is the older algorithm, kept beside the
optimal search because the two share no reduction: they agree on the
set of final memory hashes a workload reaches even where they
disagree on what reaching it costs.

*Why:* a reduction that drops a class therefore shows up as a
disagreement rather than as a smaller count. A smaller count is what
a dropped class looks like to every measurement that does not have a
second search to check against.

The backtrack-set search walks the same races without the wakeup
trees and sleep sets, so a class can cost it more than one execution.

## The observable

Every verdict compares one observable: the committed memory of every
address space and every SPU's local store at the end of a maximal
execution. That is what `observable_hash` covers: the multi-space
committed-memory hash folded with each unit's private memory (each
SPU's local store). `ScheduleStable` is stable with respect to that
observable, and the report names it on every verdict. Schedules
compare through that hash, so divergence confined to a spawned
child's address space or to one SPU's local store is witnessed.

**The observer relaxation lands on no write.** That relaxation treats
an unread write as unobserved.

*Why:* every byte is observed at the end of the run, so two writes to
overlapping bytes are dependent whatever reads fall between them.

The relaxation can land only on a resource whose final state the hash
does not cover:

- a mailbox
- a signal register
- a reservation
- a unit's registers

**A divergence confined to one of those four reports as stable.**

Named regions are a second comparison against an oracle, and they
never narrow the verdict. A run that declares none reports the same
verdict as one that declares many. `explore_with_regions` captures
named memory regions per schedule for comparison against external
baselines. A region spec that fails to resolve is captured unresolved
and fails oracle comparison loudly instead of matching zeros.

## The class count

`ScheduleStable` has a class count when the search covered one
execution per class and hit no bound. A bounded run reports no count
and can only be inconclusive.

**One dropped reversal withdraws the count for the whole run.** A
reversal is dropped when it identifies a unit that no state at that
depth can run. A search can therefore cover every outcome and still
report no count: the count is narrower than it reads.

A result has the number of drops beside the count, so an absent count
can be interpreted:

| Count | Drops | Meaning |
|---|---|---|
| absent | none | a bound stopped the search, or it claims no count of its own |
| absent | a number | that many reversals were given up |

**The drop number counts no classes.** A dropped sequence is one owed
execution; the executions its own races would have owed go uncounted.
Both searches report the number, and neither grows it with revisits,
but they count different objects:

| Search | One drop is | Example |
|---|---|---|
| backtrack-set | a prefix and a race | two races at one prefix are two |
| optimal | a depth's own frame and each sequence of the branch it could not take | two races that graft different tails under one head at one depth are two; a race that re-grafts a sequence the depth already lost, or an extension or a prefix of one, is none |

Compare each number against zero, not against the other. The
backtrack-set search claims no class count in any case, so its number
reports cover given up beside a count it never held.

[`exhaustive_cover`](../../crates/cellgov_explore/tests/it/exhaustive_cover.rs)
walks the choice tree of a small workload and finds both committed
memories it can reach. It compares the search against them: the
search reaches both, reports no count, and reports the drops that
withdrew it.

## Step footprints

`StepFootprint` holds the shared resources one step touched, and
`StepFootprint::conflicts` answers whether a swap of two steps could
change what either observes. Step pairs whose footprints do not
conflict prune as independent. The answer over-approximates: a false
dependency costs exploration budget alone, and a missed one costs
cover.

The per-case rules live in the doc comments of
[`cellgov_explore::dependency`](../../crates/cellgov_explore/src/dependency.rs):
which effects and host writes reach a footprint, how guest time (a
transfer's landing, a clock read, an LV2 handler's write, a timer
deadline) enters the relation, which commits outside a unit's effects
reach a footprint, and the kinds of shared state that reach none.

## Happens-before and races

`Execution` contains those footprints as events: one per retired step,
identified by the step's position and the unit that ran it. It builds
happens-before over that sequence from three orders, transitively
closed through one clock vector per event:

- program order: the order one unit ran its own events;
- conflict order: the order the schedule ran two events whose
  footprints conflict;
- a wake before the step it released, which no footprint pair reaches
  because the wake names a unit and the released step emits no wait.

`Execution::races` then reads the relation for the pairs that nothing
but their own conflict order keeps apart.

**An edge added here removes a race, and so removes a reversal the
search would have owed.** The relation is the one place in the module
where erring toward more order costs cover rather than budget.
