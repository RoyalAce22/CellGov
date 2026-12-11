# RSX

## RSX CPU-side completion

CellGov models the CPU-visible completion values a PS3 guest polls
as a deterministic state machine. Method parsing advances the
machine at commit boundaries. The modelled values are:

- label bytes;
- flip-status transitions;
- GPU semaphore / report posts.

The model lives in the commit pipeline's committed state beside the
reservation table and folds into `sync_state_hash`.

**FIFO cursor.** `RsxFifoCursor` has five fields:

- `put`: set only by guest writes to the control block's put slot
  (`+0x40` from the block's base).
- `get`: advanced only by the method-advance pass.
- `current_reference`: the last `NV406E_SET_REFERENCE` value,
  readable through `cellGcmGetCurrentReference`.
- `methods_stopped`: set by a select of the read-write semaphore DMA
  object. After it, the advance pass moves `get` over each method and
  executes none.
- `report_dma`: the handle the last `NV4097_SET_CONTEXT_DMA_REPORT`
  selected; unset before the first select.

Invariant: `get <= put` modulo the FIFO size.

**NV method decoder.** The decoder parses the 32-bit Fermi /
NV4097 method header, then walks the argument list from the FIFO.
The header forms are Increment, NonIncrement, Call, Return, Jump,
NewJump, plus a Malformed sentinel.

Registered handlers:

- `NV406E_SEMAPHORE_OFFSET`
- `NV406E_SEMAPHORE_RELEASE`
- `NV406E_SET_REFERENCE`
- `NV406E_SET_CONTEXT_DMA_SEMAPHORE`
- `NV4097_GET_REPORT`
- `NV4097_SET_CONTEXT_DMA_REPORT`
- `GCM_FLIP_COMMAND` (Sony extension 0xFEAC)
- `GCM_FLIP_HEAD + 4` (head 1's flip method, 0xE924)
- `GCM_DRIVER_QUEUE + 4 * h` for head slots 0 to 7 (0xE940 to 0xE95C)
- `NV4097_SET_SEMAPHORE_OFFSET`
- `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE`

The decoder handles each case as follows:

| Case                   | Action                                                                                                                  |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Unknown method         | The fallback: advance `get` past its declared argument count, tick `methods_unknown`, emit a one-shot warning.          |
| Call / Return          | Push and pop frames on an `RsxCallStack` bounded to CALL_STACK_DEPTH frames.                                            |
| Jump / NewJump         | Redirect `get` to the target address.                                                                                   |
| Malformed header       | Stop the advance with a typed stop reason instead of desynchronizing. Malformed includes, for example, an out-of-range read, an address overflow, or a wrapped cursor. |

A self-jump terminator, `RSX_ADVANCE_ITERATION_CAP` (1_000_000),
bounds runaway FIFOs. On trip, the pass emits a synthetic raw stop
word, one of:

- `CALL_STACK_OVERFLOW_RAW`
- `RSX_ADVANCE_UNDERFLOW_RAW`
- `RSX_ADVANCE_ITERATION_CAP_RAW`

**Method-advance pass.** The `rsx_consume_fifo` runtime flag gates
the pass. A title opts in through the manifest
(`[rsx] consume = true`). When enabled, the pass runs at every
commit boundary after the reservation clear-sweep:

1. Catch GET up to the MMIO control-register GET slot
   (monotonic; never pulls the cursor backward).
2. Drain from `get` to `put`, decoding headers and invoking
   handlers in address order.
3. On clean reach of PUT, project `(current_reference, get)`
   back to the control block's ref and get slots so libgcm's
   `cellGcmGetCurrentReference` poll clears.

The pass is a no-op when `get == put` and the call stack is empty.

The pass lands the handler effects itself after the walk, in FIFO
order and before the cursor mirror. Each write lands as a host
write, which clears every reservation that covers its bytes.

*Why:* on the PS3 the RSX write reaches memory before the PPU's next
`stwcx.`, so a reservation on the written granule is lost and the
`stwcx.` fails.

The walk cannot read the writes its own handlers emit, because it
reads memory as it stood before the walk.

```mermaid
flowchart TD
  cb["commit boundary, after the reservation clear sweep"] --> gate{"rsx_consume_fifo?"}
  gate -->|no| skip["no-op"]
  gate -->|yes| catch["catch get up to the MMIO GET slot (monotonic)"]
  catch --> idle{"get == put and call stack empty?"}
  idle -->|yes| skip
  idle -->|no| hdr["decode the method header at get"]
  hdr -->|Increment / NonIncrement| reg{"handler registered?"}
  reg -->|yes| run["run the handler; the pass lands its effects after the walk"]
  reg -->|no| unk["advance get past the args, tick methods_unknown, one-shot warning"]
  hdr -->|Call / Return| stack["push / pop RsxCallStack (CALL_STACK_DEPTH)"]
  hdr -->|Jump / NewJump| jmp["redirect get to the target"]
  hdr -->|Malformed| stop["stop with a typed reason"]
  run --> more{"get reached put?"}
  unk --> more
  stack --> more
  jmp --> more
  more -->|"no, under RSX_ADVANCE_ITERATION_CAP"| hdr
  more -->|"cap tripped"| word["emit a synthetic raw stop word"]
  more -->|yes| proj["project (current_reference, get) to the ref / get slots"]
```

**Effect variants.** The handlers emit four effect variants:

- `RsxLabelWrite { offset, value }` is a 32-bit big-endian write to
  the RSX label area. It lands through the host write path, so the
  reservation clear sweep and the memory hash cover it.
- `RsxReportTimerWrite { offset, value }` is one word of a report
  record's timer, which lands as `RsxLabelWrite` does. Its value
  comes from the guest time of the commit that lands it.
- `RsxFlipRequest { buffer_index }` drives the flip state machine.
  Its DONE transition sets the done bit of head 1's flip-flags word
  in the driver-info block, where libgcm reads the flip status.
- `RsxDriverQueueFlags { slot, bits }` ORs `bits` into head slot
  `slot`'s flag word in the driver-info block. The bits are in the
  word when the set reference behind the method lands.

The trace names each landed write's writer as the RSX mirror, or as
the report timer for a timer word, so it can tell FIFO-origin writes
from PPU / SPU / DMA writes. Schedule exploration counts a report
timer write as a clock read.

The pass resolves `offset` against the label base the LV2 RSX
context supplies. A report offset resolves against the report block
base, so report entry 0 and semaphore slot 0 sit at distinct
addresses. Under a label base, a handler refuses a write outside its
method's block (the semaphore block or the report block): it emits
nothing, and the runtime logs the refusal.

**Flip-status state machine.** `RsxFlipState` has three fields:

- `status` (0 = DONE, 1 = WAITING);
- `handler` (the callback address `cellGcmSetFlipHandler`
  registers; recorded, not dispatched);
- `pending`.

Status starts DONE. An `RsxFlipRequest` moves it to WAITING with
`pending = true`. The next commit boundary moves it back to
DONE with `pending = false`. Any PPU step between the two
boundaries observes WAITING.

Multiple `RsxFlipRequest`s before the next DONE transition
collapse:

- last writer wins on `buffer_index`;
- one WAITING-to-DONE transition follows.

```mermaid
stateDiagram-v2
  [*] --> DONE : initial, status 0
  DONE --> WAITING : RsxFlipRequest commit, pending = true, buffer_index recorded
  WAITING --> WAITING : further RsxFlipRequest before the boundary, last buffer_index wins
  WAITING --> DONE : next commit boundary, pending = false
```

**State-hash contribution.** The RSX committed state adds these
terms to `sync_state_hash` at every commit boundary. Each term is a
set of Multilinear-128 lanes computed on read. The terms are:

- the FIFO cursor (put / get / current_reference / methods_stopped / report_dma);
- the flip state (status / handler / pending / buffer_index);
- the two semaphore offset registers, one for the channel class
  (`NV406E_SEMAPHORE_OFFSET` to `NV406E_SEMAPHORE_RELEASE`) and one for
  the 3D class (`NV4097_SET_SEMAPHORE_OFFSET` to
  `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE`);
- the call stack;
- the seeded label base.

**Manifest flags.** Two independent manifest flags gate
participation:

- `[rsx] mirror = true` maps the RSX region and the context
  window's control block ReadWrite and enables the flip-status /
  cursor MMIO mirror. Without it, both stay
  `ReservedZeroReadable` (see
  [Guest memory layout](guest_memory.md#region-access-modes)) and
  put-pointer writes fault as `FirstRsxWrite`.
- `[rsx] consume = true` (requires `mirror`) also enables the FIFO
  consumer: the GET catch-up, method-advance drain, and
  `(current_reference, get)` MMIO writeback described above.

Each title's manifest records which flags it sets.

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
