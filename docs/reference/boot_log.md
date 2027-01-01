# Boot logs

Each boot writes four files. [Where they are](../guides/running.md#the-log-of-each-boot).

| File | Contents |
| --- | --- |
| `timeline.log` | The messages of CellGov and the guest's text, in order. Open this first. |
| `cellgov.log` | The messages of CellGov. |
| `kernel.tty` | What LV2 printed, byte for byte. |
| `game.tty` | What the guest's processes printed, byte for byte. |

```text
CellGov log, format 6
version   0.0.0, commit 3f2a91c7e, changed files, release, decrypt
started   2026-12-25T20:37:18.454Z
duration  12.0 s
host      windows x86_64, 16 threads
command   cellgov boot run --title example --max-steps 1000000
title     TEST00000 01.02, Example Title
firmware  1.00
---
           0 INFO  elf: ..\..\dev_hdd0\game\TEST00000\USRDIR\EBOOT.BIN
           0 INFO  stage: title at 0x10000
           3 TEXT  game, process 0x1000500: loading
           6 FATAL outcome: FAULT at step 6: DATA_STORAGE store
             |   registers:
             |     r0 =0x0000000000010234  r1 =0x000000003fffef80
             | recent calls:
             |   lv2: sys_process_getpid (1) returned 0x1000500: args 0x0 0x0 0x0 0x0 0x0 0x0 0x0 0x0, pc 0x1000c, unit 0, step 4
             | no return seen:
             |   lv2: sys_semaphore_wait (92): args 0x7 0x0 0x0 0x0 0x0 0x0 0x0 0x0, pc 0x2000c, unit 1, step 2
             | recent pcs:
             |   unit 0: 0x1000c 0x10010
             |   unit 1: 0x2000c
           6 INFO  run: ended, exit 10, guest fault, 6 steps
```

A log can contain guest text, and a real MAC address if one was passed with
`--console-identity`.

## Lines

`<steps so far> <level> <source>: <message>`. A line that starts with `|`
continues the message above it. A message with `-` for the steps comes from a
thread beside the boot.

| Level | Meaning |
| --- | --- |
| `FATAL` | This ended the run. |
| `ERROR` | Something failed, and the run goes on. |
| `WARN` | The run goes on with a stubbed or assumed result. |
| `INFO` | A stage of the boot, or a summary. |
| `TEXT` | A line that the guest printed. |

| Text | Meaning |
| --- | --- |
| `Not modelled: X, when Y (needs: Z)` | CellGov does not support X yet, in the case Y. Z must come first. |
| `Not provided: X (needs: Z)` | The run lacks the file X. Z gives it. |
| `<20 bytes in memory.log>` | A dump of guest memory, which is in the file `memory.log`. |
| `..\..\x`, `~\x` | A path from the folder of the run, and one from your home folder. |
| `CELL_ESRCH (0x80010005)`, `sys_process_exit (22)` | A name and its number. A number with no known name is alone. |
| `lv2: sys_timer_create (70) returned ...` | A call of the guest: `lv2` for a system call, `lv1` for a hypercall. If CellGov lacks a part of it, `Not modelled: X` comes first. Only the first such call from each address is in the log. |
| `stage: title at 0x10000` | The boot is in this stage from here on. |
| `lv2 host invariant break at X: ...` | CellGov's LV2 met a case that it does not handle, at the place X in CellGov. |
| `gaps:` | Each part that CellGov lacks and the guest asked for, with the number of times. |
| `step cap: 99840 (asked: 100000)` | The cap is a multiple of the budget. |
| `provisional_reads: 3` | Reads of RSX or SPU memory that got zeros. |
| `syscall_response_displacements: 1` | Results of system calls that the guest lost. |
| `tty_oob_captures_dropped: 1` | Guest text in memory that is not mapped. |
| `tty_bogus_fd_calls: 1` | Guest text for a channel number above 32 bits. |
| `sys_tty_write: dropped 8 bytes at 0x7fff0000: ...` | The guest printed 8 bytes that CellGov cannot read, for this reason. |
| `sys_tty_write: 4 of 8 bytes at 0x10000, process 0x1000300` | CellGov got only 4 of the 8 bytes that this process printed. |
| `process unknown` | CellGov cannot confirm which process printed the text. |
| `run: ended, ...` | How the run ended. Without it, the run is still going, was killed or crashed, or the log could not be written. |

## The calls before a failure

Each `FATAL` and `ERROR`, and the end of the run, has the last calls of the
guest:

| Text | Meaning |
| --- | --- |
| `recent calls:` | The last 64 calls that ended, oldest first. `step 4 to 9` means that the call returned in step 9. |
| `recent calls since step 120:` | An `ERROR` has only the calls since the last failure. |
| `recent calls: as above` | The guest did nothing since the last failure. |
| `recent calls: in use` | The run stopped while it changed this list. |
| `no return seen:` | Each call that is still open. A thread that hangs is here. |
| `return missed`, `return unclear` | The thread went on, or a new thread can have its place. CellGov did not see the return. |
| `recent pcs:` | The addresses of the last 64 steps, for each thread. |

## Large logs

Each file stops at 64 MiB. The log then goes on in 8 MiB files such as
`game.end-000067108864.tty`, and only the newest two stay. The number is the
file's offset in the whole log. A `WARN` says how many bytes are missing.
