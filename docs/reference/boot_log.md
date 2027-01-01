# Boot logs

Each boot writes three files. [Where they are](../guides/running.md#the-log-of-each-boot).

| File | Contents |
| --- | --- |
| `CellGov.log` | `INFO` and above, one line per message. Open this first. |
| `debug.log` | Everything. Scripts read this one. |
| `TTY.log` | The guest's output, byte for byte. |

```text
CellGov log, format 4
version   0.0.0, commit 3f2a91c7e, changed files, release, decrypt
started   2026-12-25T20:37:18.454Z
host      windows x86_64, 16 threads
command   cellgov boot run --title example --max-steps 1000000
title     TEST00000 01.02, Example Title
firmware  1.00
---
    0.000312 INFO  elf: <vfs>/dev_hdd0/game/TEST00000/USRDIR/EBOOT.BIN
   12.004410 FATAL outcome: FAULT at step 6: DATA_STORAGE store
             |   registers:
             |     r0 =0x0000000000010234  r1 =0x000000003fffef80
   12.004512 INFO  run: ended, exit 10, guest fault, 6 steps, 12.0 s
```

## Lines

`<seconds since start> <level> <source>: <message>`. A line that starts with
`|` continues the message above it.

| Level | Meaning |
| --- | --- |
| `FATAL` | This ended the run. |
| `ERROR` | Something failed, and the run goes on. |
| `WARN` | The run goes on with a stubbed or assumed result. |
| `INFO` | A stage of the boot, or a summary. |
| `DEBUG` | Details. |
| `TRACE` | Each guest step, with `--trace`. |

| Text | Meaning |
| --- | --- |
| `Not modelled: X, when Y (needs: Z)` | CellGov does not support X yet, in the case Y. Z must come first. |
| `Not provided: X (needs: Z)` | The run lacks the file X. Z gives it. |
| `<bytes 4: 0x7e800400>` | Guest memory: the byte count, then the bytes. |
| `CELL_ESRCH (0x80010005)`, `sys_process_exit (22)` | A name and its number. A number with no known name is alone. |
| `lv2: sys_timer_create (70) returned ...` | A call of the guest: `lv2` for a system call, `lv1` for a hypercall. If CellGov lacks a part of it, `Not modelled: X` comes first. Only the first such call from each address is a `WARN` or an `ERROR`. |
| `did not return yet`, `from step 7` | The call blocked its thread. Its return is a later message, which names the step of the call. |
| `gaps:` | Each part that CellGov lacks and the guest asked for, with the number of times. |
| `guest: 143 bytes at 628 of TTY.log` | The guest printed 143 bytes, at offset 628 of `TTY.log`. |
| `step cap: 99840 (asked: 100000)` | The cap is a multiple of the budget. |
| `provisional_reads: 3` | Reads of RSX or SPU memory that got zeros. |
| `syscall_response_displacements: 1` | Results of system calls that the guest lost. |
| `tty_oob_captures_dropped: 1` | Guest text in memory that is not mapped. |
| `tty_bogus_fd_calls: 1` | Guest text for a channel number above 32 bits. |
| `sys_tty_write: 4 of 8 bytes at 0x10000, process 0x1000300` | CellGov got only 4 of the 8 bytes that this process printed. |
| `process unknown` | CellGov cannot confirm which process printed the text. |
| `run: ended, ...` | The last line. Without it, the run is still going, was killed or crashed, or the log could not be written. |

Host paths, your user name and console identities are masked. `TTY.log` is not
masked.

## Large logs

Each file stops at 64 MiB. The log then goes on in 8 MiB files such as
`debug.end-000067108957.log`, and only the newest two stay. The number is the
file's offset in the whole log. A `WARN` says how many bytes are missing.

## The copy for another person

[`cellgov log share`](../cli/log.md) joins `debug.log` and the guest's text into
one file that is safer to send. It also hides:

- guest memory;
- console user names, IDs, MAC and IP addresses in the guest's text;
- numbers that could be an ID (`<hex>`);
- guest lines that it cannot check.

Registers stay, and they can hold part of an ID. Read the copy before you send
it.
