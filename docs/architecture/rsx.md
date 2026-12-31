# RSX

CellGov models only the part of the RSX that the CPU can see. A
title boot, where CellGov serves LV2's system calls itself, has two
halves:

- the CPU-side completion state in `cellgov_core::rsx`, which the
  commit pipeline advances;
- the kernel-side `sys_rsx` surface in `cellgov_lv2::host::rsx`,
  which allocates the context and lays out the blocks the guest polls.

A kernel boot, where the real LV2 kernel runs, uses neither. The kernel
opens the GPU with hypercalls, and the runtime walks the FIFO of each
context that the hypervisor made
([The FIFO walk of the kernel boot](#the-fifo-walk-of-the-kernel-boot)).

## RSX CPU-side completion

CellGov models the CPU-visible completion values a PS3 guest polls
as a deterministic state machine. Method parsing advances the
machine at commit boundaries. The modelled values are:

- label bytes;
- flip-status transitions;
- GPU semaphore / report posts.

The model lives in the commit pipeline's committed state beside the
reservation table, and folds into `sync_state_hash`: the FIFO cursor,
the flip state, the two semaphore offset registers, the call stack and
the seeded label base each add their lanes at every commit boundary.

Where to read: `cellgov_core::rsx::cursor` (the put / get / reference
cursor), `method` (the header decoder and the handler table),
`advance` (the pass and its stop words), `flip` (the flip-status
state machine) and `call_stack`.

**The method-advance pass runs at every commit boundary, after the
reservation clear sweep,** when the title's manifest opts in. It
catches `get` up to the control register's GET slot, never backward,
drains from `get` to `put` in address order, and on a clean reach of
`put` projects `(current_reference, get)` back to the control block,
so libgcm's reference poll clears. These invariants hold:

- `get <= put` modulo the FIFO size.
- A malformed header, a call stack overflow or underflow, or a
  runaway FIFO stops the pass with a typed reason rather than
  desynchronizing the cursor.
- The walk reads memory as it stood before the walk, so it cannot read
  the writes its own handlers emit.
- The pass lands the handler effects after the walk, in FIFO order and
  before the cursor mirror. Each write lands as a host write, which
  clears every reservation that covers its bytes.
  *Why:* on the PS3 the RSX write reaches memory before the PPU's next
  `stwcx.`, so a reservation on the written granule is lost and the
  `stwcx.` fails.

The trace names each landed write's writer as the RSX mirror, or as
the report timer for a timer word, so it can tell FIFO-origin writes
from PPU / SPU / DMA writes. Schedule exploration counts a report
timer write as a clock read.

The pass resolves a label write's offset against the label base the
LV2 RSX context supplies, and a report write's offset against the
report block base, so report entry 0 and semaphore slot 0 sit at
distinct addresses. Under a label base, a handler refuses a write
outside its method's block: it emits nothing, and the runtime logs the
refusal.

**Flip status changes only at commit boundaries.** A flip request moves
the status to WAITING, and the next commit boundary moves it back to
DONE, so any PPU step between the two observes WAITING. Requests before
that DONE collapse into one transition, and the last buffer index wins. The DONE transition sets the done bit of head 1's flip-flags word in
the driver-info block, where libgcm reads the flip status.

**Manifest flags.** Two manifest flags gate participation:

- `[rsx] mirror = true` maps the RSX region and the context
  window's control block ReadWrite and enables the flip-status /
  cursor MMIO mirror. Without it, both stay
  `ReservedZeroReadable` (see
  [Guest memory layout](guest_memory.md#region-access-modes)) and
  put-pointer writes fault as `FirstRsxWrite`.
- `[rsx] consume = true` (requires `mirror`) also enables the FIFO
  consumer: the method-advance pass above.

**Scope boundary.** The model does not do:

- RSX rasterisation (no pixel is produced);
- vertex or fragment shader execution;
- texture, render-target, or surface modelling;
- per-method latency distribution;
- vblank cadence;
- flip-handler callback dispatch (the address is recorded; PPU
  dispatch into it is deferred);
- performance-monitor method coverage.

The only fidelity claim is "the value the CPU polls is the
deterministic CPU-visible completion value CellGov defines for
the equivalent commit-boundary model."

## The FIFO walk of the kernel boot

`runtime/rsx_channels.rs` in `cellgov_core` runs the commands of each
GPU context that the hypervisor holds. `PUT`, `GET` and `REF` are words
of memory ([Guest memory layout](guest_memory.md#kernel-boot-layout)).
The walk runs at the end of each commit, and after events that fire
outside a commit:

1. The FIFO reads words from `GET` to `PUT` into a cache of methods.
   The I/O mappings of the hypervisor give the address of each word.
2. The channel runs the cached methods in order. A method can change
   `REF` or a semaphore, or wait for a semaphore.
3. The hypervisor runs a flip method, as it runs the flip hypercall.

A command takes no guest time.

**What it shares with the title path:** the header decoder and the byte
swap of a 3D semaphore release in `rsx::method`, and the host write,
which clears reservations. The loop,
the address of an offset and the method table are its own. A title boot
has no such context, so the walk does nothing there.

**Where it stops.** CellGov renders nothing. A method that changes only
the picture has no effect. A method that CellGov does not model, such as
a report, a notifier or a copy of data, stops the run, and so does a
malformed command. The stop names the context, the offset and the
reason.

## LV2 sys_rsx syscall surface

`cellgov_lv2::host::rsx` models the kernel-side surface PS3 LV2
exposes under syscall numbers 668, 669, 670, 671, 672, 674, and
675. 677 exists as a routed stub. The surface is one allocated RSX
context, a bump-allocated memory region, and the structures the
guest poll paths read:

- `RsxReports` (37 KB: semaphore array, notify array, report
  array);
- `RsxDriverInfo` (0x12F8 bytes; handler-queue id at offset
  0x12D0);
- `RsxDmaControl` (put / get / reference fields at offsets
  0x40 / 0x44 / 0x48 from the control block's base).

**Context window.** `sys_rsx_context_allocate` (670) opens a window
`region::WINDOW_OFFSET` (one megabyte) into the lowest 256 MB area
granule the caller's process holds nothing in, and hands libgcm its
three blocks: the DMA control block at the window's base, the
driver-info block one megabyte above it and the reports block two,
where the reference console opens them. The runtime maps the window
in the caller's space when the call commits; until then nothing is
mapped there, and the area search grants the granule like any other.
Once the window is open, the area search skips its granule.

**Iomap region.** The iomap region
`[PS3_RSX_IOMAP_BASE, +PS3_RSX_IOMAP_SIZE)` (85 MiB from
`0x4000_0000`) is composed at boot as ReadWrite (see
[Guest memory layout](guest_memory.md)).

*Why:* the IO offsets `sys_rsx_context_iomap` records then back the
title's later writes.

The init-time fill:

1. zeroes the whole region;
2. stamps every notify and report entry's timestamp field with
   `u64::MAX`;
3. stamps each report entry's trailing word with `u32::MAX`;
4. fills the semaphore block with four marker words, repeated every
   16 bytes.

*Why:* the reference console leaves those markers in every label a
caller has not set.

**Archive rows.** Each of these ordinals has a row in the
[LV2 archive](../reference/lv2/README.md) (`route.tsv`, `arm.tsv`,
`behavior.tsv`). The rustdoc under `crates/cellgov_lv2/src/host/rsx/`
describes what each arm does. 677 (`sys_rsx_attribute`) dispatches
through the routed `Unsupported` table in [LV2 host](lv2_host.md),
not a typed sys_rsx request. It returns CELL_OK with an invariant
break.

**Control-block checkpoint.** Titles whose harness expects the
[`FirstRsxWrite`](../concepts/README.md#checkpoints-where-an-observation-stops)
checkpoint hit libgcm's put-pointer write into the control block, or
an earlier write into the RSX region.
Firmware cellGcmSys.prx's `_cellGcmInitBody` runs through the
`sys_rsx` surface above.

**Single-context constraint.** At most one
`SysRsxContextAllocate` is live at a time, as on PS3 LV2. A second
allocation while a context is live returns `CELL_EINVAL`.

**State-hash contribution.** The `RsxContext` committed state adds
its scalar fields to `sync_state_hash` as lanes at every commit
boundary. The fields include:

- allocation addresses;
- counters;
- display-buffer table;
- flip mode;
- handler OPDs.

Pristine state (no `SysRsxContextAllocate`) and populated
post-allocate state have distinct lanes. A cross-runner regression
therefore surfaces at once as a hash divergence.

**Scope boundary.** sys_rsx does not do:

- RSX-side execution (the DMA-control and driver-info structs
  describe the surface; they drive nothing);
- flip-handler callback dispatch (`SysRsxContextAttribute`
  records the OPD; PPU dispatch into it is deferred);
- vblank cadence tied to sys_rsx (vblank callback registration
  is recorded, not scheduled);
- DMA-control-driven command playback (the real kernel DMAs FIFO
  commands to the RSX over a hardware channel CellGov does not
  model);
- multi-display or secondary-head configuration.

The fidelity claim is "the bytes the CPU reads from the
reports / driver-info / DMA-control regions at the points a
guest polls them match the bytes the real PS3 LV2 places there
for an equivalent single-context configuration."
