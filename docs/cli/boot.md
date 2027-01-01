# `cellgov boot`

[Command reference](README.md) | [Exit codes](exit_codes.md) | [Global options](options.md)

Boot a title through the deterministic runtime.

```
Usage: cellgov boot [OPTIONS] <COMMAND>
```

```
Firmware selection:
  --fw names an installed version and outranks the record. Without it,
  a disc title boots the firmware its install record says it shipped
  with. When the store does not hold that version, it refuses by name.
  Any other title, and a disc whose record names none, boots the only
  installed firmware. With none or several installed, the store
  refuses. A disc record names none when:
    - the disc carried no update package;
    - the install declined it;
    - the record is older than the field.
  Nothing prompts. --firmware-dir names a tree outside the store and
  marks the run unmanaged.
```

## `cellgov boot run`

Boot a title and report where it stopped.

```console
$ cellgov boot run --title flow --fw 4.93
$ cellgov boot run --title sshd --fw 4.93 --max-steps 200000 --prescan
$ cellgov boot run --title wipeout --fw 4.93 --trace --save-state-trace wipeout.state
```

```
Usage: cellgov boot run [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>> [ELF]
```

| Argument | Description |
| --- | --- |
| `ELF` | Boot this executable instead of the one the composition resolves. |

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Retire at most this many steps. Default `100000`. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--trace` | -- | Emit the binary trace stream. |
| `--profile` | -- | Report per-opcode execution counts. |
| `--profile-pairs` | -- | Report the hottest consecutive opcode pairs. |
| `--state-hash-census` | -- | Count the PPU states the run passes through and how many share a state hash. Holds 32 bytes per dispatched instruction until the run ends. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--dump-at-pc` | `HEX` | Dump PPU state each time this guest PC retires. |
| `--dump-skip` | `N` | Skip this many `--dump-at-pc` hits before dumping. Default `0`. |
| `--dump-mem-boot` | `HEX[,HEX]` | Guest addresses to dump once the image is loaded. |
| `--dump-mem-fault` | `HEX[:LEN][,...]` | Guest ranges to dump if the run faults. |
| `--patch-byte` | `ADDR=VALUE[,...]` | Bytes to overwrite in the loaded image before the first step. A page of a read-only segment refuses them. |
| `--save-observation` | `PATH` | Write the run's observation JSON here. |
| `--observation-manifest` | `PATH` | Checkpoint manifest naming the regions the observation covers. |
| `--save-boot-summary` | `PATH` | Write the run's boot summary JSON here. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. |
| `--save-spu-local-store` | `PATH` | Write one SPU unit's local store and PC here when the run stops. |
| `--spu-unit` | `ID` | The SPU unit --save-spu-local-store captures, when the run holds several. |
| `--save-operand-profile` | `PATH` | Count every retired PPU instruction by its operand classes, fused halves included, and write the ranking JSON here. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--ppu-shadow` | `PASSES` | Select predecode passes for the primary PPU thread and any PPU thread that the guest creates before its first process spawn. One of `off`, `quickened`, `fused`. Default `fused`. |
| `--no-trivial-commit` | -- | Commit every step through the full commit path. |
| `--no-guest-output` | -- | Do not show the text that the guest prints. Without this flag or --quiet, each line of it goes to stderr after the prefix `guest: `. |
| `--guest-output` | `FILE` | Write the bytes that the guest prints to this file, unchanged, also when the text is not shown. |
| `--no-log` | -- | Write no log of this boot. |
| `--log-dir` | `DIR` | Keep the logs of the last boots in this directory, instead of `log/` in the directory that encloses the PS3 VFS root. |
| `--log-level` | `LEVEL` | Write CellGov's messages down to this level to the log. The option never filters `kernel.tty`, `game.tty` or the guest's lines in `timeline.log`. The recent calls are written at every level. One of `fatal`, `error`, `warn`, `info`, `debug`, `trace`. Default `info`. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |
| `--console-identity` | `CODE,SUB_CODE,MAC` | Serve this console identity instead of the committed synthetic one: product code, product sub code and MAC address, such as 0x84,0x8,02:00:00:00:00:01. Never commit an artifact of such a run. |

```
Exit codes particular to this command:
  10  the guest faulted
  11  the step cap was reached before the checkpoint
  12  simulated time ran out before a terminal state
  13  the run completed but lost a syscall-wake response
  14  a --save-observation or --save-boot-summary artifact could not
      be produced
```

## `cellgov boot bench`

Boot a title several times and gate the set against its anchor.

```console
$ cellgov boot bench --title flow --fw 4.93
$ cellgov boot bench --title wipeout --fw 4.93 --runs 5 --no-anchor-check
$ cellgov boot bench --all --runs 1
```

```
Usage: cellgov boot bench [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>|--all>
```

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Step cap; defaults to the cap the anchor was recorded at. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--checkpoint` | `process-exit\|first-rsx-write\|pc=0xADDR` | Stop condition, overriding the manifest's. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. It records a state hash per step, which makes the run a divergence diagnostic instead of a throughput measurement. |
| `--save-load-profile` | `PATH` | Write a JSON profile of the regions that each load site reads. The profile also counts loads that the store buffer answers. Profiling invalidates throughput measurements. |
| `--run-index` | `N` | Index this measurement reports on its `BENCH_RESULT` line. A run set stamps each of its children. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |
| `--console-identity` | `CODE,SUB_CODE,MAC` | Serve this console identity instead of the committed synthetic one: product code, product sub code and MAC address, such as 0x84,0x8,02:00:00:00:00:01. Never commit an artifact of such a run. |
| `--all` | -- | Gate every declared cell of every registry title, one after another; `--fw` / `--game-ver` narrow the cells. |
| `--no-anchor-check` | -- | Drop the anchor gate for a measurement-only run. |
| `--runs` | `N` | Subprocess measurements to take. With `1` the determinism gate compares nothing, and the set reports that. Default `3`. |
| `--strict-perf` | -- | Fail when the runs reach no throughput verdict. Use it only on a host that runs nothing else; elsewhere the spread measures the host. |
| `--save-tally` | `PATH` | With `--all`, write the sweep's tally here as tab-separated rows: a `cells`, `verdict` header, then one count per verdict. |

```
Exit codes particular to this command:
  15  --strict-perf is set and the run set reaches no throughput
      verdict

With --all, every declared cell of every registry title runs in turn,
one summary line each, and the status is the worst cell's: 3 when a
set broke determinism, 5 when a cell moved off its anchor, 4 when a
cell's boot failed, 15 as above, 1 when a declared cell has no anchor
or no cell ran at all. A cell the registry declares pending, or whose
firmware or dump is not installed, is reported by name and gates
nothing.
```

## `cellgov boot bench-once`

One bench measurement, with no run set around it and no anchor gate.

```console
$ cellgov boot bench-once --title flow --fw 4.93 --max-steps 50000
```

```
Usage: cellgov boot bench-once [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Step cap; defaults to the cap the anchor was recorded at. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--checkpoint` | `process-exit\|first-rsx-write\|pc=0xADDR` | Stop condition, overriding the manifest's. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. It records a state hash per step, which makes the run a divergence diagnostic instead of a throughput measurement. |
| `--save-load-profile` | `PATH` | Write a JSON profile of the regions that each load site reads. The profile also counts loads that the store buffer answers. Profiling invalidates throughput measurements. |
| `--run-index` | `N` | Index this measurement reports on its `BENCH_RESULT` line. A run set stamps each of its children. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |
| `--console-identity` | `CODE,SUB_CODE,MAC` | Serve this console identity instead of the committed synthetic one: product code, product sub code and MAC address, such as 0x84,0x8,02:00:00:00:00:01. Never commit an artifact of such a run. |

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
