# Interpreters

## Execution units

Two crates hold the interpreters, and each owns its loaders:

- **`cellgov_ppu`**: the PPC64 interpreter of the PPE, the PPU ELF64
  loader, the SPRX parser and relocation applier for decrypted firmware
  modules, the PRX import-table parser and the firmware-set selection.
  The PPU coverage page, which `cellgov dev ppu-coverage-gen` writes,
  lists the instructions it decodes and executes.
- **`cellgov_spu`**: the SPU interpreter (128 x 128-bit registers,
  256 KB local store, the channel file) and the SPU ELF loader.

`cellgov_boot` composes them: it loads the firmware set and the title,
binds imports and runs each module's `module_start`. The NID name
database for diagnostics lives in `cellgov_ps3_abi::nid`.

Neither unit writes committed shared memory directly. Every
guest-visible write leaves a unit as an effect, and each unit reads
the frozen committed view its step was given.

### PRX loading

These rules hold across the parser, the selection and the load:

- **Pointers resolve through relocations.** A module's metadata
  pointers (its TOC, export and import ranges, per-library tables,
  exported stubs and entry OPDs) are `R_PPC64_ADDR32` targets. Both
  parsers read each one through the relocation that patches its slot.
  *Why:* an SDK is free to leave the bare addend in the slot, and the
  relocation makes a parsed address agree with the one the loader
  publishes.
- **Segments are addressed by program-header position.** A relocation
  names its target and value segment by PT_LOAD index, and some SDK
  versions pad the table with zero-sized placeholders. The selection
  refuses the same relocation shapes the applier refuses, so a module
  the load would reject is pruned instead of taking the firmware set
  down with it.
- **Exports are keyed on (namespace, NID).** *Why:* a NID that several
  modules export under different library names then cannot rebind
  across them. An import with no firmware export is patched to the
  unresolved-import trampoline (see the [LV2 host](lv2_host.md)) and
  attributed to the library that requested it.
- **The load set follows the binary.** A game loads the provider
  closure of the namespaces its binary statically imports. A firmware
  executable builds its import tables at runtime, so it loads every
  viable module in the install.
- **Nothing drops silently.** A module that cannot load is pruned with
  a typed, reported reason, and a `module_start` that faults in guest
  code is skipped with a named witness.

### SPU isolation facility

The SPU isolation facility is out of scope. The SPU unit always runs
nonisolated:

- the IS bit of `SPU_RdMachStat` reads zero [CBEA p:141 s:9.8];
- no isolation state or isolated area exists;
- the run-control isolation exit and load requests are not
  modelled, which is how a CBE without the facility treats them
  [CBEA p:92 s:8.5.1].

*Why:* on the PS3 the facility runs the platform's own secure
modules. No game-visible SPU program enters it, and CellGov keeps
key material and decryption out of its default build.

The facility is the CBEA's one optional facility
[CBEA p:34 s:2.2.3]. It has these parts
[CBEA p:178 s:11.1], [CBEA p:179 s:11.2]:

- isolated load and exit states;
- an isolated area of local store no other unit can reach;
- an authentication and decryption master key;
- a random-number function.

### SPU local-store ordering

An SPU load always sees the SPU's own most recent store. But
instruction fetches and external local-store writes are weakly
consistent with SPU loads and stores. A store into the instruction
stream therefore might or might not be fetched before a `sync`, and
a channel write to execution state might or might not govern the
next instruction before a `sync.c` [SPU-ISA p:254 s:13.1],
[SPU-ISA p:255 s:13.3], [SPU-ISA p:256 s:13.5], [SPU-ISA p:258 s:13.9].

The SPU unit executes one instruction at a time against its own
local store. Every store is therefore visible to the next load and
the next fetch.

An MFC transfer reads and writes local store when it completes,
between two of the unit's steps [CBEA p:173 s:10.3]:

- a get's bytes land then;
- a put reads its source then, one bus request of up to 128 bytes at a
  time, front to back [Kistler2006 p:16 s:DMA flow].

A load or fetch sees a get's bytes once the tag group reads
complete. A store to a put's source before then reaches the part of
the put the MFC has not read yet.

Every channel write the unit accepts governs the next instruction.
The channels that set execution state refuse with an
unsupported-channel fault.

The SPU unit's ordering is one of the outcomes the architecture
allows: the one a program that places its barriers correctly sees. `sync`,
`sync.c` and `dsync` decode as their own instructions and order
nothing further.

A recompiled program that depends on a store being fetched without a
`sync` is therefore not caught by an SPU run here. A traced run
records each barrier's location as a `Barrier` trace record.

## Predecoded instruction shadow

The PPU keeps a `PredecodedShadow` over its text: every aligned
instruction word decoded once at load, so the hot-path fetch is a
bounds check plus an array index. [ErtlGregg2003 p:4 s:2] Efficient
interpreters keep a flat, sequential layout of the decoded
operations, like machine code. [Bala2000 p:2 s:2] The cache is keyed
by the guest binary address of the code it stands for.

At build time the shadow can quicken common idioms into specialized
variants and fuse frequent adjacent pairs into one dispatch entry; the
`cellgov_ppu::shadow` doc comments own both passes and their idioms.

### Invalidation and refresh

A write over predecoded code marks the affected slots stale via
`invalidate_range`. Two kinds of write do this:

- a guest store the commit applies: `SharedWriteIntent`,
  `ConditionalStore`, an RSX label write or an RSX report timer
  write;
- a host write through `Runtime::host_write`, such as a DMA transfer
  as it lands.

The loaders' own writes are host-side. PRX relocation and import
binding (GOT slot patching) write guest memory through the loader's
staging while a module loads, and no unit commits them as a store.

The invalidation is eager: the first fetch after the commit runs the
new word, with no `icbi` and no `isync`. The PPE can run the old word
until the program completes the instruction-modification sequence
[PPC-Book2 p:11 s:1.8], because its L1 instruction cache does not
snoop [CBE-Handbook p:145 s:6.1.6.1]. A fetch in the store's own batch
reads the old word, so the word an unsynchronized fetch runs depends
on the batch budget. A traced run records each such fetch; see
[synchronization](synchronization.md).

The invalidation is widened to fused-pair partners so both halves
transition together.

The runtime falls back to raw fetch + decode until
`refresh(pc, raw)` repopulates a slot. Refresh re-applies quickening
but not fusion. [Bala2000 p:7 s:6 Fragment Cache Management] A flushed
cache entry is regenerated when its address is executed again.

Slot lifecycle:

```mermaid
stateDiagram-v2
  state "Decoded (plain variant)" as Decoded
  state "Quickened (Li, Mr, Nop, ...)" as Quickened
  state "Fused (super-pair, partner slot Consumed)" as Fused
  state "None (decode failure)" as Failed
  state "Stale (raw fetch + decode each visit)" as Stale
  [*] --> Decoded : ELF load decodes every aligned word
  [*] --> Failed : word does not decode
  Decoded --> Quickened : quickening pass
  Decoded --> Fused : super-pairing pass
  Decoded --> Stale : invalidate_range
  Quickened --> Stale : invalidate_range
  Fused --> Stale : invalidate_range, widened to the partner
  Stale --> Quickened : refresh(pc, raw) re-applies quickening only
  Stale --> Decoded : refresh(pc, raw), no idiom matched
```
