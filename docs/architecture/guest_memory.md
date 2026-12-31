# Guest memory layout

`cellgov_mem::GuestMemory` is a set of regions, each with a label, a
page-size class and an access mode. An access resolves to the one
region that holds all of its bytes; an access that straddles two
regions or reaches a gap has none.

Each boot builds its regions in its own layout:

- the title boot, where CellGov serves LV2's system calls itself,
  keys its regions by LV2 virtual address ([Title boot
  layout](#title-boot-layout));
- the kernel boot, where the real LV2 kernel runs under CellGov's
  hypervisor, keys its regions by real address ([Kernel boot
  layout](#kernel-boot-layout)).

## Title boot layout

For a title, the `boot run` driver builds these regions, matching the
canonical PS3 LV2 virtual-address layout. High addresses are at the top.
Green regions are `ReadWrite`, grey regions are
`ReservedZeroReadable` (the default), and the dashed box is a range the
boot leaves without a region.

```mermaid
block-beta
  columns 1
  spu["<b>spu_reserved</b><br/>0xE0000000 - 0xFFFFFFFF<br/>512 MB, ReservedZeroReadable"]
  child["<b>child_stacks</b><br/>0xD0101000 - 0xDFFFFFFF<br/>255 MB - 4 KB, ReadWrite"]
  stack["<b>stack</b><br/>0xD0000000 - 0xD0100FFF<br/>1 MB + 4 KB, ReadWrite"]
  rsx["<b>rsx</b><br/>0xC0000000 - 0xCFFFFFFF<br/>256 MB, ReservedZeroReadable"]
  gap1["no region at boot<br/>0x45500000 - 0xBFFFFFFF<br/>sys_mmapper and 1 MB-page areas from 0x50000000"]
  iomap["<b>rsx_iomap</b><br/>0x40000000 - 0x454FFFFF<br/>85 MB, ReadWrite"]
  main["<b>main</b><br/>0x00000000 - at most 0x3FFFFFFF<br/>up to 1 GB, ReadWrite"]

  classDef rw fill:#b7e4c7,stroke:#2d6a4f,color:#000
  classDef reserved fill:#d9d9d9,stroke:#555,color:#000
  classDef gap fill:none,stroke:#888,stroke-dasharray:5 5,color:#888
  class main,iomap,stack,child rw
  class rsx,spu reserved
  class gap1 gap
```

| Label          | Purpose                                                                                                                                                                  |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `main`         | User memory: EBOOT PT_LOAD segments, TLS, firmware PRX images, allocator pool. Size is `max(ELF footprint + 2 MiB PRX headroom, 1 GiB)`, capped by `PS3_RSX_IOMAP_BASE`. |
| `rsx_iomap`    | Backing for `sys_rsx_context_iomap` (672); libgcm FIFO command-buffer allocations land here                                                                              |
| `rsx`          | Video / RSX local memory -- placeholder, reads zero and are counted                                                                                                      |
| `stack`        | Primary-thread stack (page-4K); the stack starts at 0xD0001000 and holds the largest `PROC_PARAM.primary_stacksize` the kernel adopts                                     |
| `child_stacks` | Stacks of PPU threads spawned by `sys_ppu_thread_create`: the rest of the 256 MB stack segment. A new stack takes the lowest range no uncollected thread holds, so a joined or exited thread's range is reused |
| `spu_reserved` | SPU-shared range -- same provisional semantics as RSX; an MFC transfer into its SPU thread window reaches the target thread, as the runtime pipeline describes; a Raw SPU's create maps its 1 MB problem-state window `ReadWrite` inside it, and its destroy returns it |

`sys_rsx_context_allocate` (670) adds three more when it opens the RSX
context window, one megabyte into the lowest area granule the process
holds nothing in (see [RSX](rsx.md)): `rsx_control`, the window's
1 MB DMA control block, with the RSX region's access and caching-inhibited,
where libgcm's put-pointer write trips `FirstRsxWrite`; `rsx_context`, the first
16 KB of the 1 MB driver-info block above it, `ReadWrite`; and
`rsx_reports`, the first 64 KB of the 1 MB reports block above that,
`ReadWrite` and caching-inhibited. The console backs each block only
that far.

The region map does not track `main`'s internal sub-layout; the
region stays flat. Within it:

- firmware PRX images load from the first page past the ELF's
  PT_LOAD segments;
- the main thread's 64 KB TLS area takes the first 64 KB page past the
  ELF, the HLE trampolines and the firmware PRX images;
- `sys_memory_allocate`'s 64 KB-page blocks start where the TLS area
  ends; its 1 MB-page blocks go in a 256 MB area outside `main`.

*Why:* the allocator base sits above the ELF because real PS3 LV2
shares `0x00010000-0x0FFFFFFF` between the loaded binary and the
allocator pool. Matching that layout lines guest pointer values up
across runners.

## Kernel boot layout

In the kernel boot, CellGov builds no LV2 virtual layout. The kernel
builds it with `write_htab_entry`, and the PPU reaches it through
translation: the case of a thread with supervisor registers in
[PPU access routing](#ppu-access-routing). `run_kernel_from_entry` in
`cellgov_boot` builds these regions, keyed by real address. High
addresses are at the top, every region is `ReadWrite`, and the dashed
boxes are ranges the boot leaves without a region.

```mermaid
block-beta
  columns 1
  gpukept["<b>gpu labels, gpu reports, gpu device 8, gpu device 1</b><br/>parts of 0x280_8FE0_0000 - 0x280_8FFF_FFFF<br/>the 2 MB of the GPU's local memory that lv1 keeps"]
  gpulocal["<b>gpu local memory</b><br/>0x280_8000_0000 - 0x280_8FDF_FFFF<br/>254 MB"]
  gpufifo["<b>gpu fifo words</b><br/>from 0x280_00C0_0040<br/>12 bytes for each context slot"]
  priv1["<b>spu_privilege_1</b><br/>from 0x200_0040_0000<br/>windows of each physical SPU"]
  area["<b>spu_area</b><br/>from 0x200_0000_0000<br/>windows of each physical SPU"]
  alloc["<b>lv1 allocated memory</b><br/>0x12000000 - 0x1999FFFF<br/>the partition's memory past the real mode region at 4.93"]
  gap3["no region<br/>0x11010000 - 0x11FFFFFF"]
  shadow["<b>lv1 shadow pages</b><br/>0x11000000 - 0x1100FFFF<br/>16 pages of 4 KB"]
  gap4["no region<br/>0x1080C000 - 0x10FFFFFF"]
  gpuinfo["<b>lv1 gpu driver info</b><br/>0x10800000 - 0x1080BFFF<br/>48 KB"]
  gap2["no region<br/>0x10100000 - 0x107FFFFF"]
  htab["<b>lv1 page table</b><br/>0x10000000 - 0x100FFFFF<br/>1 MB"]
  gap1["no region<br/>from the real mode size to 0x0FFFFFFF"]
  real["<b>lv2 real</b><br/>0x00000000 - the real mode size<br/>128 MB at 4.93, 16 MB at 1.50, 1.94 and 3.70"]

  classDef rw fill:#b7e4c7,stroke:#2d6a4f,color:#000
  classDef gap fill:none,stroke:#888,stroke-dasharray:5 5,color:#888
  class gpukept,gpulocal,gpufifo,priv1,area,alloc,shadow,gpuinfo,htab,real rw
  class gap1,gap2,gap3,gap4 gap
```

| Label                  | Real address  | Holds                                                                                                                   |
| ---------------------- | ------------- | ----------------------------------------------------------------------------------------------------------------------- |
| `lv2 real`             | `0x0000_0000` | The partition's real mode region. Each kernel segment lies at its real address: its link address with EA bits 0 and 1 cleared. |
| `lv1 page table`       | `0x1000_0000` | The hashed page tables of the address spaces that the hypervisor constructs, which the PPU's table search reads. Its size is the largest table that the hypervisor constructs. |
| `lv1 shadow pages`     | `0x1100_0000` | The shadow pages of the logical SPEs.                                                                                   |
| `lv1 allocated memory` | `0x1200_0000` | The pages of the regions that `allocate_memory` creates.                                                               |
| `lv1 gpu driver info`  | `0x1080_0000` | lv1's area of the GPU open, which holds the driver info blocks.                                                         |
| `gpu fifo words`       | from `0x280_00C0_0040` | The words `PUT`, `GET` and `REF` of the channel of each context slot, caching-inhibited. They are registers of the GPU. Each other byte of the GPU's registers, `0x280_0000_0000 - 0x280_01FF_FFFF`, is an unmodelled span, apart from the register words of the audio device. |
| `gpu local memory`     | `0x280_8000_0000` | The 254 MB of the GPU's local memory that `gpu_memory_allocate` can give, caching-inhibited. A load gets the bytes that the CPU stored last. |
| `gpu labels`, `gpu reports`, `gpu device 8`, `gpu device 1` | in `0x280_8FE0_0000 - 0x280_8FFF_FFFF` | The parts that CellGov holds of the 2 MB of local memory that lv1 keeps, caching-inhibited: the labels, notifiers and reports of each context slot, the page of device 8, and the start of the region of device 1. Each other byte of the 2 MB is an unmodelled span. |
| `spu_area`             | from `0x200_0000_0000` | The local store and the registers that the model answers, in the area of each physical SPU. An SPU unit stands behind each area, stopped until the kernel starts it: a committed store reaches it, and the run stops at an access that the model does not answer. The rest of each area is an unmodelled span. |
| `spu_privilege_1`      | from `0x200_0040_0000` | The interrupt status registers, `MFC_DSISR` and `MFC_DAR` of each physical SPU, which only the hypervisor accesses. A store clears bits of a status register, and replaces the word of `MFC_DSISR`. The window of `MFC_DAR` is mapped from the first MFC command of the SPU. Each mapped window of the two areas stays mapped when lv1 takes the SPU back. |

### The real mode region

`lv2 real` is as long as the partition's real mode size, the
repository node `bi.pu.1.rm_size` of the firmware:

- 128 MB at 4.93, from a console capture of the repository;
- 16 MB at 1.50, 1.94 and 3.70, from the repository dump.

Both hardware threads hold a partition whose real mode limit is that
size. A real-mode access at or past the limit takes the storage
interrupt before CellGov looks for a region. Every real-mode access
below the limit reads `lv2 real`. A kernel segment that reaches past
the real mode size stops the boot before the first step.

### The hypervisor's storage

The partition only ever sees logical partition addresses, so CellGov
chooses the storage bases. Each base meets two conditions:

- It lies above the real mode region of every firmware that CellGov
  serves. A real mode size that reached the page table storage would
  make two regions overlap, and the boot would not start.
- Each byte of its storage is at or below `STORED_MEMORY_LIMIT`, so an
  entry that maps one of its pages stores the WIMG of memory.

CellGov's [hypervisor](hypervisor.md) fills the storage when it answers
these hypercalls:

- `construct_virtual_address_space` gives each address space its own
  page table in the page table storage, at the first multiple of the
  table's size past the tables before it. `write_htab_entry` writes the
  entries of the named address space's table, and
  `select_virtual_address_space` loads SDR1 with that table's address.
- `construct_logical_spe` gives each logical SPE the next shadow page
  of the shadow storage; see
  `cellgov_ps3_abi::lv1::spe::WRITE_HTAB_SHADOW_PAGE_SIZE_R3`.
- `allocate_memory` places the pages of each region it creates in the
  allocated storage, at the first multiple of the region's page size
  past the regions before it; see
  `cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_AREA_SIZE`.
- `gpu_context_allocate` writes the driver info block of the new
  context in lv1's area of the GPU open; see
  `cellgov_ps3_abi::lv1::gpu`.

### Device mappings

The device bus adds no region. `map_device_dma_region` maps memory
that the partition holds at a range of bus addresses in a device's DMA
region. `map_device_mmio_region` maps a device's MMIO region at a
logical partition address. The hypervisor keeps each mapping as a
record in its device bus state: the bus, the device, the bus address,
the logical partition address and the length, and for an MMIO mapping
the page shift.

## Region access modes

`RegionAccess` is a three-variant enum, not a boolean flag.

*Why:* an enum prevents the variants from being collapsed by
accident.

| Variant                    | Reads                                                                                                                                               | Writes                            | Used for                                                                                                 |
| -------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------- |
| **`ReadWrite`**            | Go through the region's backing bytes. A read of an unsourced byte, one with no known value, fails.                                                 | Go through the backing bytes, except in a read-only span of a protected memory, which faults with `MemError::ReservedWrite`. | Normal user memory.                                                                                      |
| **`ReservedZeroReadable`** | Return the region's zero-init bytes and bump `GuestMemory::provisional_read_count`.                                                                 | Fault with `MemError::ReservedWrite`. | The default for RSX and SPU-reserved.                                                                |
| **`ReservedStrict`**       | Via the legacy `GuestMemory::read`, return `None`. Via `GuestMemory::read_checked`, fault with `MemError::ReservedStrictRead { addr, region }`.       | Fault with `MemError::ReservedWrite`. | Opted into with the CLI's `--strict-reserved`; used by tests asserting no code path touches the region. |

`ReservedZeroReadable` maps the address space without real
semantics and surfaces silent zero-reads in `boot run`'s end-of-boot
summary. An observation region over such a range is refused
([comparison.md](comparison.md)).

An access in no region faults with `MemError::Unmapped(FaultContext)`.
`FaultContext` contains the faulting address and the labels of the
nearest mapped regions below and above it. A fault at `0xB0000000`
therefore reports "between `main` and `rsx`".

## PPU access routing

The PPU interpreter routes fetches, loads and stores by three
different paths:

- **Fetches** read the bytes of the region that holds the pc,
  within the span `GuestMemory::fetch_code` allows. A title's memory fetches only
  the code spans its loaders declare, above its text floor; a fetch
  outside them takes the instruction storage interrupt.
- **Loads** read the region views of the batch's frozen committed
  memory.
- **Stores** check the region views, then go through
  `Effect::SharedWriteIntent`. A store to a byte no region holds, or
  into a region that refuses writes, faults at the store with nothing
  staged. The one exception is a whole aligned word store to a device
  register word that the device accepts, which the commit applies
  through the device's rule.

A thread with no supervisor registers sees one view per region. A
thread with supervisor registers sees only the pieces of regions its
translations reach, at their effective addresses. Every read of a
`ReservedZeroReadable` view is logged, so a raw-slice read of the
reserved-zero RSX / SPU ranges reaches the trace as a
`ReservedRegionRead` record, as a host-side `GuestMemory::read` does.

## Per-process address spaces

A spawned process gets its own `GuestMemory` instance, not a
window into the boot map. `Runtime::spaces` (`SpaceTable`) holds:

- the child instances keyed by `AddressSpaceId` (space 0 is the
  boot process, backed by `Runtime::memory`),
- a unit-to-space tag map,
- the child spaces' reservation tables, and
- the registered shared mappings.

`SpaceTable` is pure data. It is part of `RuntimeSnapshot` and
enters two hashes:

- the sync-state hash, as lanes (child-space presence, tags,
  mappings, child reservations);
- the committed-memory hash (child contents).

An empty `SpaceTable` adds nothing to either.

Equal numeric addresses in different spaces never alias. Every
consumer touching guest memory for a unit resolves through the
unit's space tag. The LV2 direct-commit channel resolves one too:

- `apply_lv2_effects` takes the space: the syscall caller's for
  dispatch effects, and the expiring waiter's for expiry effects.
- `commit_bytes_at` takes the unit whose pointer it writes through
  and resolves that unit's space itself.

### Shared mappings

Cross-process shared memory is an explicit registration. A shared
mapping specifies a segment size and a set of `(space, base)` views,
installed all-or-nothing.

The fanout covers three writers: the committed store, the RSX label
write and the DMA landing.

A committed write through one view:

- fans out to every sibling view (including a second view in the
  same space);
- clears reservations on covered lines in the sibling spaces;
- invalidates predecoded code at the translated alias ranges.

The storing unit of a committed store keeps its own reservation over
those lines, as it keeps it over the view it stored through. A label
write spares no unit.

*Why:* every view identifies one reservation granule.

A DMA landing inside a view:

- fans out the same way;
- clears the same lines;
- invalidates predecoded code at its destination and at every
  alias, on every unit, as a committed store does.

*Why:* a transfer can deliver the code a unit runs next.

Atomic `ConditionalStore` through a shared view is unmodeled and
refuses loudly.

A DMA transfer outside the SPU thread window resolves both its ends
in space 0. The fanout is therefore the only part of such a transfer
that reaches another space.

The RSX subsystem reads and mirrors space 0 only. The advance pass
lands its writes in space 0, whichever space the commit's batch
came from.

```mermaid
flowchart LR
  w["committed write through view A"] --> va
  subgraph s0 ["space 0 (boot process)"]
    va["view A"]
    vc["view C (second view, same space)"]
  end
  subgraph s1 ["space 1 (spawned child)"]
    vb["view B"]
  end
  va -->|same bytes| vb
  va -->|same bytes| vc
  vb -.->|clear covered reservations| r1["space 1 reservation table"]
  va -.->|invalidate alias ranges| shadow["PredecodedShadow"]
  dma["DMA landing in view A"] --> va
```

### Keyed sys_mmapper mappings

An ipc-keyed `sys_mmapper` map registers its window as a view of
that key's segment. The guest never declares the mapping. Instead,
each map of a keyed handle passes its key into the region-install
drain, which records the window against the key.

A key mapped inside only one address space stays bookkeeping and
never enters the shared table. A single-process boot's hash
channels are therefore byte-identical to a run with no keyed maps.

When a second address space attaches, the key promotes:

- every recorded window becomes a view;
- each view is seeded from the first view's bytes, with the
  reservations it overwrites cleared.

Seeding covers all views, not only the attaching one.

*Why:* until promotion each window was an independent zero-filled
region, and a repeat map inside the first space would otherwise
stay stale forever.

Later attaches append to the live mapping and seed the same way.

These are refused with a named witness and never join the mapping:

- a view whose length disagrees with the segment;
- a window with no backing region.

```mermaid
stateDiagram-v2
  state "Bookkeeping (window recorded, not shared)" as Bookkeeping
  state "Promoted (live shared mapping)" as Promoted
  [*] --> Bookkeeping : first keyed map in one space
  Bookkeeping --> Bookkeeping : repeat map in the same space
  Bookkeeping --> Promoted : a second space attaches, every window becomes a view seeded from the first
  Promoted --> Promoted : later attach appends a view, seeded the same way
  Bookkeeping --> Refused : length disagrees or no backing region
  Promoted --> Refused : length disagrees or no backing region
```
