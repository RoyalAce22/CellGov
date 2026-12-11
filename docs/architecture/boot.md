# Firmware loading and boot

Every module the boot loads is verified against the install's
manifest, so unusable installed firmware never degrades silently into
a firmware-less run.

## Userspace surface (firmware-loaded)

CellGov boots a PS3 title with its userspace PS3 surfaces loaded from
the user's PUP install as Sony-authored firmware SPRX modules, not
Rust reimplementations: sysPrxForUser, cellGcmSys, cellSysutil,
cellSpurs, cellSaveData and cellFs among them. The PRX loader resolves
each game import to a firmware OPD and writes that address into the
GOT slot, so every PPU `bl` reaches the firmware module's code
directly. Two firmware modules that publish one export library resolve
by first-wins shadowing, and a declared `module_start` divergence
stands in for a process CellGov does not model; see below.

## Boot pipeline

The boot takes the firmware directory of the selected firmware entry
(its `dev_flash/sys/external/`), or the tree `--firmware-dir` names,
and runs these steps in order:

1. Load the EBOOT into guest memory, decrypting an SCE-wrapped image at
   load time, and parse its import tables.
2. Scan every module in the install, verify each against the manifest,
   and derive the title's load set with
   `prx_loader::selection::select_import_closure` (game versus
   firmware-executable rules in [execution_units.md](execution_units.md)).
3. Load the closure through the atomic-batch relocation applier, in
   dependency order, and surface its exports.
4. Resolve every game GOT slot against the firmware exports keyed on
   (namespace, NID); a miss goes to the
   [unresolved-import trampoline](#the-unresolved-import-trampoline).
5. Pre-initialize TLS from the game's PT_TLS segment.
6. Run each loaded module's `module_start` in dependency order. A
   faulting start is skipped with a witness, and a fault in a thread
   the start spawned is logged while the start continues.
7. Run the game's CRT0 from the ELF entry point.

`_sys_prx_load_module` / `_sys_prx_get_module_list` resolve against
the registered closure rather than echoing the path-pointer.

## Where the boot lives

`cellgov_boot` owns every stage below. `cellgov_cli` owns:

- the argument parsing
- the progress bar
- the report text
- the exit status

The library writes to no console. It narrates through a `BootSink`
the CLI implements over stdout and stderr. A refusal reaches the CLI
as a `BootError` rather than ending the process itself.

The one exception is the spawn loader. It runs inside `Runtime::step`,
so it returns its refusals as `ProcessSpawnLoadError`. The runtime
rolls the spawn back and fails the syscall
([lv2_host.md](lv2_host.md), "Process model and spawn").

## Firmware directory resolution

The directory comes from the install record under
`<vfs>/.cellgov/installs/firmware/`, so it follows a relocated or
re-versioned entry. The boot refuses, instead of running without
firmware, when the store:

- has no firmware entry
- has an entry whose tree is gone

A store holding several entries refuses until `--fw` names one or the
title's record names the firmware its disc shipped
([title_harness.md](title_harness.md#version-selection)).

A root still holding the layout that came before the store is refused
by name. The refusal lists what to remove and the install command
that rebuilds it. That layout is either:

- a flash mount at the root
- a record filed where the store files none

A probe that can neither find that residue nor show its absence is
its own refusal.
*Why:* no reader behind it re-asks.

There is no migration path and no second resolver.

`CELLGOV_NO_FIRMWARE_DIR=1` asks for a run without firmware
deliberately. The boot then loads no PRX, and every game import
routes to the unresolved-import trampoline.

## Atomic firmware-set loading

Firmware-set loading is one atomic pipeline. Guest memory sees the
fully loaded module or none of it.

The relocation applier in
[`cellgov_ppu::sprx::load_prx`](../../crates/cellgov_ppu/src/sprx/load.rs)
stages each parsed SPRX's segment bytes, BSS zero-fill, and reloc
patches into a single `cellgov_mem::StagingMemory`. It commits them
with one `drain_into`. A faulting reloc discards the whole batch.

Cross-module dependency edges feed a Kahn topological sort in
[`prx_loader::graph`](../../crates/cellgov_ppu/src/prx_loader/graph.rs).
SCC-based cycle attribution names only the cycle's participants, not
their downstream consumers. `start_modules` then invokes each
module's `module_start` in topo order.

## Manifest verification

Every loaded module is verified against the installed firmware's
`firmware.toml` manifest. The manifest is written by
`cellgov firmware install` and located at or up to two levels above
the firmware dir. The post-decrypt SHA-256 must match the manifest
entry. Each of these is a fatal boot error:

- a file missing from the manifest
- a digest mismatch
- a firmware dir without a manifest

*Why:* unusable installed firmware never degrades silently into a
firmware-less run.

The verified identity (PUP hash + image version) enters
`Lv2Host::sync_partial` and so `sync_state_hash`. Two runs over the
same firmware install produce byte-identical state hashes, and a
different install moves them.

## Whole-manifest check

The boot checks the modules it loads. Checking the whole manifest is
a separate, on-demand pass.
*Why:* the digests cover post-decrypt bytes, and decrypting every
entry costs more than a boot should.

The pass reports each module that:

- is missing
- no longer yields the recorded image
- yields no module image at all

A vault short of a key stops that pass rather than reporting the tree
as changed.
*Why:* a module the current vault cannot open is a gap in the vault.
Reading it as a divergence would blame the store for the reader's
configuration.

A manifest covering no module is refused rather than passing over
zero entries.

## The unresolved-import trampoline

A NID without a matching export is patched to a guest-resident
_unresolved-import trampoline_: one OPD per NID, whose body issues
`Lv2Request::UnresolvedImport { nid }`. A call through that slot
becomes a structured diagnostic fault instead of a jump into
uninitialised memory.

## The decrypt feature

The decrypt node exists only in a build with the `decrypt` cargo
feature of `cellgov_install` / `cellgov_cli`. A default build links
no key material and exposes no decrypt entry point. It boots
plaintext ELFs and PRXes, and refuses an SCE-wrapped executable or
module with `SceError::DecryptFeatureDisabled`, naming the feature.

The key material is not in the binary either. Decryption reads the
operator's `KeyVault` from one of:

- `CELLGOV_KEYS`
- the vault imported beside the VFS root the run names --
  `.cellgov/keys/keys.toml` in the directory holding `--vfs-root`'s
  `dev_hdd0`, so `vfs/.cellgov/keys/keys.toml` by default

The vault loads once per process, on the first SCE-wrapped image. A
run with no vault refuses that first SELF by name (`SceError::Keys`).

An NPDRM image met under an APP-only key policy keeps its own refusal
in either build.
*Why:* no build could open it.

## Spawned processes

A process the title spawns runs steps 1-5 again in its own address
space. The spawn loader:

- parses the child's import table
- loads its closure from the same verified candidate set (decrypted
  once per boot that spawns, on the first spawn)
- patches its GOT
- seeds TLS
- stages the `module_start` pass

The runtime parks the child's primary unit until the step loop has
run that pass ([lv2_host.md](lv2_host.md), "Process model and
spawn").

The child's region is sized by the boot's `main` rule with the same
1 GiB floor, so the fixed TLS, kernel-context and HLE-heap addresses
exist in every process. Fault and stack-walk diagnostics read every
byte through the faulting unit's own space.

## Firmware-set boot is unconditional

Title boot exercises the firmware modules end to end. The synthetic
autotest ELFs go the same way: they import `sysPrxForUser` NIDs that no
HLE module binds, so their harness resolves an installed firmware set
and passes it explicitly, and refuses to run without one.
*Why:* without a firmware set every such import lands on the
unresolved-import trampoline, which is a different trajectory rather
than a slower one.

## Duplicate export libraries

**Two firmware modules publishing the same export library resolve by
first-wins shadowing.**

- The first module to claim a library name keeps it.
- The later module still loads, with that one library dropped.
- The shadowing is recorded.

*Why:* the PS3 does the same through a per-library-name lock,
skipping the second publisher's copy while the module loads normally.
A hard error here would refuse a firmware set that boots on hardware.

## The RSX CPU-side surface

The RSX CPU-side completion surface stays in Rust (`cellgov_core::rsx`,
see [rsx.md](rsx.md)). The firmware cellGcmSys.prx loads from the PUP,
and its init routes the register reads through that surface. The
`FirstRsxWrite` checkpoint fires on the first guest write to the
control register.

## Declared module_start divergences

A firmware `module_start` that waits on a process CellGov does not
model is treated as a declared high-level divergence rather than run
to completion. A `module_start` with no such declaration runs in
full. `cellSysutil_Library`'s `module_start` is one declared
divergence.

*Why:* it is the consumer side of a process-shared producer-consumer
ring whose producer runs in the system/VSH process. CellGov does not
model that process, so no external producer would ever deliver the
record it waits on.

For this `module_start`, CellGov:

- seeds the first producer record into the slot-state shared memory
  (registered by ipc key when the keyed
  `sys_mmapper_allocate_shared_memory` create runs, applied on the
  first map of that key)
- arms a ring-state-aware wake for the system-namespace condition
  variables
- returns `CELL_OK` from the `module_start` without executing the
  producer-fed wait

The `--disable-module-start-hle-stubs` boot override forces the
honest low-level path, which stalls `AllBlocked` at the producer-fed
wait.

Two things carry a boot past firmware init: this seeded divergence, and
the program-authority id that `sys_ss_access_control_engine` serves
from the SELF header (see
[Process privilege](lv2_host.md#process-privilege)), which lets
`libsysmodule` create its load lock instead of skipping it.

## Scope

Per-title boot trajectories, checkpoints and cross-runner verdicts are
data, not architecture: the generated
[title matrix](../reference/titles/README.md) holds each title's row,
and the cell's `NOTES.md` under
`tests/fixtures/<content-id>/cross_runner/fw-<ver>/<game-ver>/` its
narrative.
