# CellGov Architecture

CellGov is a deterministic Rust runtime that interprets PS3 PPU and SPU
code and produces replayable execution traces. It is the oracle for
static recompilation: it tells a recompiler, and every faster
execution tier, what the correct output is. It is set up
to use a real PS3 as its reference, and it also compares its output
with recorded RPCS3 observations.

One rule governs the design: **no execution unit publishes
guest-visible state directly. All state changes pass through one
ordered pipeline.** Everything else in these documents follows from
it.

How the pieces connect:

```mermaid
flowchart LR
  elf["PS3 ELF / SELF + firmware PUP modules"] --> units
  subgraph rt ["CellGov runtime"]
    units["PPU / SPU execution units"] -->|effects| commit["commit pipeline"]
    commit -->|syscalls| lv2["LV2 host"]
    lv2 -->|effects| commit
  end
  commit --> trace["binary trace + state hashes"]
  commit --> obs_c["Observation (CellGov)"]
  rpcs3["patched RPCS3, oracle-mode config"] -->|memory dump| bridge["rpcs3_to_observation"]
  bridge --> obs_r["Observation (RPCS3)"]
  obs_c --> cmp["compare / diverge / zoom"]
  obs_r --> cmp
  trace --> cmp
  cmp --> verdict["convergence verdict, first divergent step"]
```

## Map

| Document | The question it answers |
| --- | --- |
| [workspace.md](workspace.md) | Which crate owns what, and which way may dependencies point? |
| [guest_memory.md](guest_memory.md) | How is guest memory laid out and reached? |
| [runtime_pipeline.md](runtime_pipeline.md) | How does one step commit, roll back and trace? |
| [execution_units.md](execution_units.md) | How do the PPU and SPU units load and run guest code? |
| [lv2_host.md](lv2_host.md) | How does a syscall reach its handler, and what state does LV2 keep? |
| [hypervisor.md](hypervisor.md) | How does CellGov answer in lv1's place, and which invariants hold its answers? |
| [synchronization.md](synchronization.md) | How do sync primitives block and wake, and how do reservations work? |
| [rsx.md](rsx.md) | How does CellGov complete RSX work on the CPU side? |
| [boot.md](boot.md) | How does a firmware set and a title boot? |
| [schedule_exploration.md](schedule_exploration.md) | How are alternate schedules enumerated? |
| [comparison.md](comparison.md) | How are two runs compared and the first divergence found? |
| [title_harness.md](title_harness.md) | How are titles declared, anchored and checked? |
| [microtests.md](microtests.md) | How do the microtests check CellGov against the console? |
| [ci.md](ci.md) | How do the CI workflows and the local gates check a commit? |

The [documentation map](../README.md) lists the other parts of `docs/`.
For per-crate detail and module layout, run
`cargo doc --no-deps --open` and read the crate-level doc comments.
