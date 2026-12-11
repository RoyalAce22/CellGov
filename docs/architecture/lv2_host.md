# LV2 host

`cellgov_lv2` owns the LV2 state machine. `cellgov_lv2` contains:

- the image registry
- the thread group table
- the PPU thread table
- the child-stack allocator
- syscall classification
- syscall dispatch

How a guest `sc` reaches an answer:

```mermaid
flowchart TD
  sc["guest sc"] --> lev{"LEV = 0?"}
  lev -->|no| hv["CellGov's hypervisor, no request"]
  lev -->|yes| sup{"thread has supervisor registers?"}
  sup -->|yes| vec["system call interrupt at the kernel's vector, no request"]
  sup -->|no| timer{"141 / 142?"}
  timer -->|yes| fast["runtime timer fast path: TimerWakeQueue, no classify arm"]
  timer -->|no| classify["classify into Lv2Request"]
  classify -->|malformed| mal["Malformed: CELL_EINVAL + invariant break"]
  classify -->|typed variant| arm["dedicated arm in dispatch_route"]
  classify -->|routed Unsupported| routed["routed table: named errno or stub, invariant break"]
  classify -->|no arm| null["null backend: CELL_ENOSYS + dispatch.unsupported_stub"]
  arm --> disp{"Lv2Dispatch"}
  disp --> imm["immediate: r3 + effects (ImmediateRegisters adds r4..r7 writes)"]
  disp --> blk["Block: park with a PendingResponse"]
  disp --> wk["WakeAndReturn / BlockAndWake: wake waiters (synchronization.md)"]
```

## Host state

**The host's fields live in three buckets.**

- `Lv2State` -- the hashed guest-visible state. Every primitive
  table, allocator cursor, and dispatch-steering map folds into the
  runtime's `sync_state_hash` at each commit boundary as
  Multilinear-128 lanes.
- `Lv2Derived` -- guest-visible but unhashed. Each field's doc
  identifies where a divergence in it is caught instead (typically
  the hashed guest memory its effects settle into).
- `Lv2Observability` -- witness counters and diagnostic logs behind
  one `observability()` accessor. It is provably inert: wiping every
  instrument after each committed step yields byte-identical state
  traces (the `obs_null_sink` gate).

**Adding a field to `Lv2State` without a lane decision is a compile
error.**
*Why:* `Lv2State::sync_partial` opens with an exhaustive destructure
(no rest pattern).

**The dispatch tick is not host state.** The router snapshots it once
per dispatch and threads it to the arms that stamp effect timestamps.

## Argument width

**A u32-typed field in a register with high bits is refused.** A
u32-typed field arrives in a 64-bit argument register. The classifier
refuses a register that has high bits, so a typed variant never holds
a narrowed field.

`Unsupported` hands the raw registers past that gate. Every
`Unsupported` arm binds its own u32 fields under the same rule. A
violation returns CELL_EINVAL with a `dispatch.arg_high_bits` break,
before the arm's own argument tests run.

**An `int`-typed field is the low word of its register.** The console
reads the low word of `sys_ppu_thread_set_priority`'s `int`; for every
other `int` field the reading is CellGov's.

The kernel answers a u32 field with high bits per call: one pointer
reads its low word, another answers CELL_EFAULT. Arms whose call the
console has answered follow it; for the rest the refusal above is
CellGov's.

## Archive rows and requests with no ordinal

**Every ordinal that reaches an arm has a row in the
[LV2 archive](../reference/lv2/README.md).**

- `route.tsv` identifies the arm.
- `arm.tsv` records its fidelity.
- The curated `behavior.tsv` records what the modelled behaviour
  rests on and which test pins it.

What each arm does is its rustdoc under `crates/cellgov_lv2/src/host/`.

**The ordinal is the extracted fact; its name is attributed.** The
archive's `name.tsv` records the name CellGov's `lv2_syscalls!` macro
gives it beside what the other committed sources say.
`conflicts.tsv` keeps every disagreement.

**Three requests have no ordinal.**

- `Hypercall` -- a request with LEV != 0. The PPU yields every LEV=1
  sc, and the runtime sends that
  call to CellGov's hypervisor (`crates/cellgov_lv1/`)
  before it classifies anything, so no such request reaches LV2. If one does, it
  returns CELL_EINVAL with an invariant break.
- `Malformed` -- a request whose fields the classifier could not
  bind. It returns CELL_EINVAL with an invariant break.
- `UnresolvedImport` -- fires when CRT0 calls through a GOT slot
  whose NID matched no firmware export. See below.

**An `UnresolvedImport` returns CELL_EINVAL.** The PRX loader patches
such slots to a guest-resident trampoline OPD. The trampoline loads
the NID into r4 and issues this pseudo-syscall. The dispatcher logs
`dispatch.unresolved_import` (NID and `module::name`) and returns
CELL_EINVAL.
*Why:* the next observable effect is a structured fault, not control
flow into junk PCs.

## Timer sleep (141 / 142)

**`sys_timer_usleep` and `sys_timer_sleep` take a runtime fast path
and never reach `Lv2Host::dispatch`.** They have no `classify` arm, and
`route.tsv` marks them `runtime_fast_path`, not a coverage gap. A
non-zero interval parks the caller on the `TimerWakeQueue`, the
deterministic `(deadline, seq)` queue that also expires timed waits.
The queue is snapshot-captured, state-hashed and traced.

## PPU threads

**`PpuThreadTable` in `cellgov_lv2::ppu_thread` tracks every
PS3-visible PPU thread:** the primary, seeded at host construction,
and each child of `sys_ppu_thread_create`. **The scheduler sees only
the opaque `UnitStatus::Blocked`.** The guest-facing
`GuestBlockReason` lives beside the thread table; diagnostics read it,
and the scheduler never does.

**The thread table is the child-stack arena's only record.** A thread's
stack base and size are part of its hashed state, and a thread that
leaves the table frees its range.
*Why:* the console reuses a joined thread's stack, and a separate
record of live blocks could drift from the threads that hold them.

**The arena is host-global; the backing memory is not.** A stack block
installs as a region in the creator's address space, so a thread that a
child process creates stacks inside that process.

**Mid-run PPU units come from the `PpuFactory` hook on `Runtime`,**
which the CLI boot path installs, as SPU units come from the SPU
factory.
*Why:* `cellgov_core` stays independent of `cellgov_ppu`.

## Process privilege

**A few syscalls respond differently by the booting executable's
privilege.** The kernel lets a system process do things it refuses a
retail game. CellGov derives that privilege from the executable
itself, not a per-title switch.

The SELF header yields two independent facts:

- **Program authority id**, from the identification header. Its top
  28 bits identify a CoreOS SELF (the system shell and the other
  firmware executables). A raw ELF with no SELF wrapper falls back
  to the retail-application id `0x1010_0000_0100_0003`.
- **Capability flags**, from the plaintext capability supplemental
  header (`type == 1`), readable without decryption; its first word
  `ctrl_flag1` contains the root and debug masks.

Predicates over those two facts decide "may this process do X".
`_sys_prx_register_module` (484) consults them: only a CoreOS
process may hand the kernel its own import tables.

**The masks are mirrored as-is rather than reduced to disjoint bits.**
*Why:* the masks overlap and their bit semantics are unconfirmed even
in the reference implementation.

## Process model and spawn

**The LV2 host contains a process identity table, one entry per guest
process.** Each entry records:

- ppid
- authority id
- capability flags
- exit status

The boot process is pre-seeded under the pid LV2 assigns the first
user process (`cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID`).
Units bind to a pid after spawn; unbound units belong to the boot
process. Every entry field and every unit binding is a lane of the
host's partial of `sync_state_hash`.

**A spawned child is a process of its own.** `_sys_process_spawn` and
`sys_process_spawns_a_self2` load the child image into a fresh address
space through the host-injected `ProcessSpawnLoader`. The child holds
its own relocated copies of its firmware modules and runs its own
`module_start` pass. A shared mapping stays the only channel through
which two spaces see the same bytes ([guest_memory.md](guest_memory.md)).
A failed spawn unwinds the whole spawn: the space, the reservations,
the unit tags and the pid. A child's `sys_process_exit` finishes only
that process's units and leaves the boot process untouched.

## Null backend for unmodeled syscalls

**Any syscall not refused by the firmware census and without a
typed-variant arm dispatches to the null backend.** The **null
backend** is an ABI-honest per-syscall "not implemented" response,
traced as a first-class event.

- The default arm returns `CELL_ENOSYS` and emits a
  `dispatch.unsupported_stub` invariant-break record naming the
  syscall number.
- Arms whose LV2 contract names a different refusal return that errno
  instead (e.g. `sys_rsx_context_attribute`'s unknown-package fallback
  returns `CELL_EINVAL`).

**The runtime never returns a blanket `CELL_OK` for a path it did not
execute.**
*Why:* an unmodeled syscall cannot contaminate downstream guest state
with a fabricated result the guest consumes as truth.

**The null backend enforces a routing-layer claim.** Every guest
syscall reaches either a dedicated arm or the honest traced "not
implemented" response, never a default arm's blanket success.

How much real LV2 behavior each *dedicated* arm reproduces is a
separate per-arm property. The levels are:

- fully modeled
- simplified kernel-visible state
- plausible values with no backing state

**That per-arm map is code in `cellgov_lv2::request::fidelity`,**
rendered to `arm.tsv` in the [LV2 archive](../reference/lv2/README.md) under a
drift-checked test. The map has two halves:

- The typed half is an exhaustive match a new arm cannot skip.
- The routed-`Unsupported` half is a const table whose membership a
  dispatch probe gates.

**The traced records feed cross-runner analysis.** An
unmodeled-syscall diagnostic on a title's boot path identifies a
specific gap, either:

- a **divergent honest gap** (RPCS3 delivers a real result where
  CellGov ENOSYS-es; an implementation target), or
- a **convergent honest gap** (CellGov's not-implemented response
  already agrees with RPCS3, because RPCS3 diverges from hardware the
  same way; a coincidence of two gaps, not a target, and the
  diagnostic can downgrade once a classifier emerges).

The convergence sections of [concepts/](../concepts/README.md)
define that honest / convergent / divergent vocabulary; the
cross-runner [title matrix](../reference/titles/README.md) shares it.

## In-memory filesystem

**The `sys_fs_*` surface routes through an in-memory blob store,**
`Lv2Host::fs_store` (`cellgov_lv2::fs_store::FsStore`). Its path table,
open files and open directories are lanes of the sync-state hash, so a
content swap or a stray read shows up as a state-hash divergence. The
firmware's cellFs surface reaches the same store through the raw
syscalls.

**The file system is read-only, and the dispatch layer enforces it for
every mount.** Host-side permissions play no part. Blob registration is
single-write, so content cannot change under an open fd.

**A path the manifest does not register resolves through
`FsMountTable`.** Each mount holds a guest prefix and an ordered list
of host roots, and the bytes a lookup reads enter the store for the
rest of the boot. These rules hold:

- **No escape.** Candidate resolution is pure path arithmetic. It
  refuses `..` and any segment with a host separator or drive marker,
  so a title cannot leave its roots, and the result does not depend on
  the host operating system.
- **Root order is shadowing order.** The earliest root that holds a
  name decides the hit and its type, so an update tree sits over a base
  tree without a merge on disk. A root the host declines to read stops
  the lookup with a named refusal rather than falling through.
- **Directory listings are snapshots.** `sys_fs_opendir` merges every
  root that holds the directory into one listing in a fixed order, so
  later reads do not depend on host file system order.

Per-title content files and mounts come from the title manifest; see
`cellgov_boot::content` and the [title harness](title_harness.md).
