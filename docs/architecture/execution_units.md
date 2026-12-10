# Interpreters

## Execution units

### PPU

**PPU (`cellgov_ppu`)**: PPC64 interpreter with 32 GPRs, 32 FPRs, PC,
CR, LR, CTR, XER (carry tracked), FPSCR, VRSAVE, VSCR, TB, and 32
vector registers.
The FPSCR move instructions read and write FPSCR, except the reserved
bit 20 and NI, which the PPE does not implement and which read 0, so
results always follow IEEE 754. A floating-point record form copies
FPSCR bits 0:3 to CR1. The arithmetic instructions,
the multiply-add forms included, and the conversions read the rounding
mode, except that the `z` forms round toward zero. The arithmetic, conversion and estimate instructions write their
FPSCR status, except that a convert to integer leaves FPRF unchanged; the
compares set FPCC, VXSNAN and VXVC. The exception enables change what
these instructions write: with VE or ZE set, an invalid operation or a
zero divide leaves the target register and FPRF unchanged; with OE or UE
set, an overflowed or tiny result is written with its exponent adjusted
by 1536, or 192 for a single result.

The `PpuInstruction` set covers:

- integer arithmetic and logic;
- D-form / DS-form / indexed loads/stores with and without update
  (including DS-form `lwa` and the full indexed-with-update family);
- byte-reversed indexed loads/stores (`ldbrx`, `lwbrx`, `lhbrx`,
  `sdbrx`, `stwbrx`, `sthbrx`);
- string moves (`lswi`, `lswx`, `stswi`, `stswx`);
- trap (`tw`, `td`, `twi`, `tdi`);
- `dcbz`;
- `sc`;
- the VMX unaligned and element-indexed load/store family (`lvlx`,
  `lvrx`, `stvlx`, `stvrx`, `lvebx`/`lvehx`/`lvewx`,
  `stvebx`/`stvehx`/`stvewx`, `lvxl`, `stvxl`, `lvsl`, `lvsr`);
- conditional branches with LR/CTR/AA variants;
- 64-bit multiply and divide families;
- signed and unsigned multiply-high;
- rotate and mask families (`rlwinm`, `rlwnm`, `rldicl`, `rldicr`,
  `rldic`, `rldcl`, `rldcr`, `rldimi`);
- floating-point arithmetic and conversion (`fmadd`, `fmul`, `fdiv`,
  `fcmp`, `fsel`, `frsp`, `fctiwz`, `fcfid`);
- VMX VX-form and VA-form vector ops;
- SPR/CR moves;
- atomic load-reserve / store-conditional pairs;
- count-leading-zero (`cntlzd`);
- record-form variants (`addic.`, `andis.`);
- the defined PowerPC instructions the PPE does not implement
  (`popcntb`, `mcrxr`, `fre`, `frsqrtes`, `eciwx`, `ecowx`, `tlbia`,
  `mtsr`, `mtsrin`, `mfsr`, `mfsrin`), which execute to an
  illegal-instruction fault, as does an `mfspr` or `mtspr` of a
  reserved SPR and an `lq` whose RT is its RA;
- the supervisor and hypervisor instructions (`rfid`, `hrfid`,
  `mfmsr`, `mtmsr`, `mtmsrd`, `lq`, `stq`, the `slb` and `tlb`
  families) and an `mfspr` or `mtspr` of a privileged SPR, which
  execute to a privileged-instruction fault in problem state.

The variant count also includes:

- the shadow's quickening rewrites (`Mr`, `Li`, `Lis`,
  `Slwi`/`Srwi`/`Sldi`/`Srdi`, `Clrlwi`/`Clrldi`, `RlwinmMask`, `Nop`,
  `CmpwZero`, `CmpdZero`, `Bdnz`, `BcTrue`, `BcFalse`, `Blr`);
- the `Fused` variant, whose `FusedPair` holds the super-pair
  fusions (`LwzCmpwi`, `LwzMtlr`, `MflrStw`, `MflrStd`, `LiStw`,
  `CmpwiBc`, `CmpwBc`, `CmpdiBc`, `CmpdBc`, `CmplwBc`, `LdMtlr`,
  `LdLd`, `StdStd`, `LbzuCmpwi`, `LduLdu`, `CmpdNor`, `ExtswBlr`,
  `OrAdd`, `LisOri`, `LdRlwinm`, `AddiBc`, `OrRlwinm`, `LwzLwz`,
  `StdLwz`, `LdLdAny`, `OrB`, `LbzLbz`, `MtlrAddi`, `RldiclRldicl`,
  `OriAnd`, `RldicrOris`, `OrOr`, `OrBc`, `OrLwz`, `OrBctrl`,
  `LdAddi`, `LwzOr`);
- the `Consumed` placeholder.

### PPU loaders

`cellgov_ppu` also owns the loaders:

- PPU ELF64, with PT_LOAD and PT_TLS segment handling;
- the SPRX parser for decrypted PS3 firmware modules, with
  relocation appliers for the types in
  `cellgov_ppu::sprx::APPLIER_SUPPORTED_TYPES` (the single list; the
  firmware reloc census consults it too);
- the PS3 PRX import-table parser.

**Pointers resolve through relocations.** Both parsers read their
pointers through the relocation that patches each slot, not from the
file word in it. These are all `R_PPC64_ADDR32` targets:

- a module's TOC;
- its export and import ranges;
- its per-library table pointers;
- its exported stub vaddrs;
- its entry-point OPDs.

*Why:* an SDK is free to leave the bare addend in the slot and let
the relocation supply the value segment's vaddr. Resolving through
the relocation makes a parsed address agree with the one the loader
publishes at that slot.

**Segments are addressed by program-header position.** The applier
addresses segments by program-header position, not by which two
PT_LOADs hold bytes.

*Why:* a module has two PT_LOADs with content, text and data. But a
relocation identifies its target and value segment by PT_LOAD
index, and some SDK versions pad the table with zero-sized
placeholders.

A placeholder supplies an index and nothing else. The applier
refuses a relocation that:

- names a segment index past the module's PT_LOAD count;
- patches into a placeholder;
- measures its addend from a placeholder;
- names no value segment at all. That addend is a whole address,
  which the applier cannot rebase under a base it chose.

The selection check refuses the same four shapes the applier does.
A module the load would reject is therefore pruned instead of
taking the firmware set down with it.

The NID lookup database lives in `cellgov_ps3_abi::nid`;
`lookup(nid)` resolves human-readable names for fault diagnostics.

### PRX import resolution

The PRX loader resolves every game import to a firmware OPD where
one exists.

Firmware exports are keyed on (namespace, NID), the library name
each import entry contains.

*Why:* a NID that several modules export under different library
names then cannot rebind across them.

Imports with no matching firmware export are patched to the
unresolved-import trampoline (see the [LV2 host](lv2_host.md)
syscall table). Each unresolved NID is attributed to the library
that requested it.

`prx_loader::selection::select_import_closure` derives the load set
per title:

- a game loads the provider closure of the namespaces its binary
  statically imports;
- a firmware executable, which builds its import tables at runtime,
  loads every viable module in the install.

A module that cannot load is pruned with a typed, reported reason,
never silently dropped. Reasons include:

- unprovided import;
- a relocation the applier cannot address;
- duplicate module identity.

The selected set loads in topological-sort order. `module_start` is
invoked per module under a synthetic kernel-context OPD. A
`module_start` that faults in guest code is skipped with a named
witness instead of aborting the boot.

### Boot overrides

`boot run` and `boot bench` take two flags for firmware-loading
experiments:

- `--prx-base HEX` overrides the firmware PRX load address;
- `--skip-module-start` bypasses `module_start` for a firmware PRX
  whose initializer corrupts state under CellGov's LV2 coverage.

Both are boot overrides: the run identity names them, and no anchor
gates a run that sets one.

### SPU

**SPU (`cellgov_spu`)**: 128x128-bit register file, 256 KB local
store, channel file. It implements RR / RI7 / RI10 / RI16 / RI18 /
RRR forms covering:

- constant formation;
- integer arithmetic and logic;
- compare;
- branch;
- shuffle and rotate;
- load and store;
- channel operations.

The SPU unit communicates with the runtime only through effects. It
never reads or writes committed shared memory directly.
`cellgov_spu` includes an SPU ELF loader.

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

The PPU keeps a `PredecodedShadow` over the main text region. Every
4-byte-aligned instruction word is decoded once at ELF load time
into a flat `Vec<Option<PpuInstruction>>` indexed by
`(pc - base) / 4`, with `None` marking decode failure.

The hot-path fetch is a bounds check plus an array index instead of
a raw-memory read plus decode. [ErtlGregg2003 p:4 s:2] Efficient
interpreters keep a flat, sequential layout of the decoded
operations, like machine code. [Bala2000 p:2 s:2] The cache is keyed
by the guest binary address of the code it stands for.

The run selects which of two optimization passes run at shadow build
time:

1. **Quickening.** Common idioms rewrite into specialized variants.
   See [Quickening](#quickening).
2. **Super-pairing.** Frequent 2-instruction sequences fuse into
   single dispatch entries. See [Super-pairing](#super-pairing).

### Quickening

Common idioms rewrite into specialized variants that skip redundant
work:

- `addi rT, 0, imm` -> `Li`
- `addis rT, 0, imm` -> `Lis`
- `or rA, rS, rS` -> `Mr`
- `rlwinm` subsets -> `Slwi`/`Srwi`/`Clrlwi`/`RlwinmMask`
- `ori 0, 0, 0` -> `Nop`
- `cmpwi crF, rA, 0` -> `CmpwZero`
- `cmpdi crF, rA, 0` -> `CmpdZero`
- `rldicl`/`rldicr` subsets -> `Clrldi`/`Sldi`/`Srdi`
- `bc` subsets -> `Bdnz`/`BcTrue`/`BcFalse`
- `bclr` subset -> `Blr`

Candidates come from instruction profiling data (> 0.5% frequency
threshold).

[Brunthaler2010 p:2 s:2] Quickening rewrites an instruction from its
generic implementation to an optimized derivative in place.
[Brunthaler2010 p:3 s:3.2] The variants worth building are chosen
from a frequency analysis of the executed instructions.

### Super-pairing

Frequent 2-instruction sequences fuse into single dispatch entries:

- `lwz + cmpwi` -> `LwzCmpwi`
- `li + stw` -> `LiStw`
- `mflr + stw` -> `MflrStw`
- `lwz + mtlr` -> `LwzMtlr`
- `mflr + std` -> `MflrStd`
- `ld + mtlr` -> `LdMtlr`
- `ld + ld` -> `LdLd`
- `std + std` -> `StdStd`
- `cmpwi + bc` -> `CmpwiBc`
- `cmpw + bc` -> `CmpwBc`
- `cmpdi + bc` -> `CmpdiBc`
- `cmpd + bc` -> `CmpdBc`
- `cmplw + bc` -> `CmplwBc`
- `lbzu + cmpwi` -> `LbzuCmpwi`
- `ldu + ldu` -> `LduLdu`
- `cmpd + nor` -> `CmpdNor`
- `extsw + blr` -> `ExtswBlr`
- `or + add` -> `OrAdd`
- `lis + ori` -> `LisOri`
- `ld + rlwinm` -> `LdRlwinm`
- `addi + bc` -> `AddiBc`
- `or + rlwinm` -> `OrRlwinm`
- `lwz + lwz` -> `LwzLwz`
- `std + lwz` -> `StdLwz`
- `ld + ld` -> `LdLdAny`
- `or + b` -> `OrB`
- `lbz + lbz` -> `LbzLbz`
- `mtlr + addi` -> `MtlrAddi`
- `rldicl + rldicl` -> `RldiclRldicl`
- `ori + and` -> `OriAnd`
- `rldicr + oris` -> `RldicrOris`
- `or + or` -> `OrOr`
- `or + bc` -> `OrBc`
- `or + lwz` -> `OrLwz`
- `or + bcctrl` -> `OrBctrl`
- `ld + addi` -> `LdAddi`
- `lwz + or` -> `LwzOr`

The second slot is marked `Consumed`. The fused entry retires both
slots; a branch that reaches the second slot runs the word stored
there.
Candidates come from adjacent-pair profiling data (> 1% frequency
threshold).

[ErtlGregg2003 p:20 s:6.3] Combining common sequences of VM
instructions into superinstructions reduces the number of
dispatches executed.

### Fetch loop

The fetch loop resolves one instruction per iteration from the
current PC. Batching over precomputed basic-block lengths was
measured and rejected.

*Why:* the loop-carried window state a batch must carry costs more
than the address resolution it removes.

### Invalidation and refresh

A write over predecoded code marks the affected slots stale via
`invalidate_range`. Two kinds of write do this:

- a guest store the commit applies: `SharedWriteIntent`,
  `ConditionalStore`, an RSX label write or an RSX report timer
  write. A bench boot reports each `SharedWriteIntent` or
  `ConditionalStore` that lands in declared code on its
  `BENCH_CODE_WRITE_LINES` and `BENCH_CODE_WRITE_DETAIL` lines;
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

The invalidation is widened to super-pair partners so both halves
transition together.

The runtime falls back to raw fetch + decode until
`refresh(pc, raw)` repopulates a slot. Refresh re-applies quickening
but not super-pairing. Fusable pairs refreshed after invalidation
therefore run as separate dispatches until the next full shadow
rebuild. [Bala2000 p:7 s:6 Fragment Cache Management] A flushed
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
