# Boot logs

Each boot writes four files. [Where they are](../guides/running.md#the-log-of-each-boot).

| File | Contents |
| --- | --- |
| `timeline.log` | The messages of CellGov and the guest's text, in order. Open this first. |
| `cellgov.log` | The messages of CellGov. |
| `kernel.tty` | What LV2 printed, byte for byte. |
| `game.tty` | What the guest's processes printed, byte for byte. |

If a boot fails, open `timeline.log` and find the first `FATAL`. A boot that hangs
has none: read `no return seen:` near the end.

```text
CellGov log, format 6
version   0.0.0, commit 3f2a91c7e, release, decrypt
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
             | recent calls:
             |   lv2: sys_process_getpid (1) returned 0x1000500: args 0x0 0x0 0x0 0x0 0x0 0x0 0x0 0x0, pc 0x1000c, unit 0, step 4
             | no return seen:
             |   lv2: sys_semaphore_wait (92): args 0x7 0x0 0x0 0x0 0x0 0x0 0x0 0x0, pc 0x2000c, unit 1, step 2
             | recent pcs:
             |   unit 0: 0x1000c 0x10010
           6 INFO  run: ended, exit 10, guest fault, 6 steps
```

The head describes the run. Each line after it has the number of steps so far, a
level and a message. A line that starts with `|` continues the message above it.

## Levels

`--log-level` sets the lowest level in the log. The default is `info`.

| Level | Meaning |
| --- | --- |
| `FATAL` | This ended the run. |
| `ERROR` | Something failed, and the run goes on. |
| `WARN` | The run goes on with a stubbed or assumed result. |
| `INFO` | A stage of the boot, or a summary. |
| `DEBUG` | Each call of the guest, and other details. |
| `TRACE` | Each step. This also needs `boot run --trace`. |

`TEXT` is a line that the guest printed. The option never drops one, and it does
not change the `.tty` files. The end of the run is in the log at every level.

## Messages

| Text | Meaning |
| --- | --- |
| `Not modelled: X (needs: Z)` | CellGov does not support X yet. Z must come first. |
| `Not provided: X (needs: Z)` | The run lacks the file X. Z gives it. |
| `lv2: ...`, `lv1: ...` | A system call, and a hypercall. |
| `gaps:` | Each part that CellGov lacks and the guest asked for, with the number of times. |
| `<20 bytes in memory.log>` | A dump of guest memory. The file `memory.log` has it. |
| `run: ended, ...` | How the run ended. Without it, the run still goes on or was killed. |

## The calls before a failure

Each `FATAL` and `ERROR`, and the end of the run, has the last calls of the
guest.

| Text | Meaning |
| --- | --- |
| `recent calls:` | The last 64 calls that ended, oldest first. An `ERROR` has only the calls since the last failure. |
| `no return seen:` | Each call that is still open. A thread that hangs is here. |
| `return missed`, `return unclear` | CellGov did not see the return. |
| `recent pcs:` | The addresses of the last 64 steps, for each thread. |

## Large logs

Each file stops at 64 MiB. The log then goes on in 8 MiB files such as
`game.end-000067108864.tty`, and only the newest two stay. The text
`12 bytes dropped at 67108864 of game.tty` says how much is missing.
