# The format of a boot log

`boot run` and `dev repository-census` write `CellGov.log` for each boot.
[The guide on running](../guides/running.md#the-log-of-each-boot) says where
the file is and how to turn it off. This page describes its lines, for a
person who reads a log and for a script that takes one apart.

```text
CellGov log, format 1
version   0.0.0, commit 3f2a91c7e, changed files, release, decrypt
started   2026-12-25T20:37:18.454Z
host      windows x86_64, 16 threads
command   cellgov boot run --title example --max-steps 1000000
title     TEST00000 01.02, Example Title
firmware  1.00
---
    0.000312 INFO  elf: <vfs>/dev_hdd0/game/TEST00000/USRDIR/EBOOT.BIN
    0.012907 WARN  warning: base declares system version 03.4000, and the selected firmware 1.00 is older
   12.004410 ERROR outcome: FAULT at step 6: DATA_STORAGE store
             |   registers:
             |     r0 =0x0000000000010234  r1 =0x000000003fffef80
```

## The head

The first lines are the head, and the line `---` ends it. The first line has the
number of the log format, which is 1. The number changes when a script that
reads the old format can no longer read the new one.

Each other line of the head is a field: a name, spaces up to column 10, and a
value. Both commands write the same fields in this order:

| Field | Value |
| --- | --- |
| `version` | The version of CellGov and the build, in the parts below. |
| `started` | The start of the run in UTC, to the millisecond, in the form of RFC 3339. The run folder has the same time in its name. |
| `host` | The system family, the processor type and the number of threads that the host gives to CellGov. |
| `command` | The command line. |
| `title` | The title ID, the version from the `PARAM.SFO` of the installed title or its update, and the name. A title that is not installed or has no such version has `version unknown`. A title that is built beside its manifest has its short name in the place of the ID. A census has `none` and the kernel. |
| `firmware` | The version of the firmware, or `none` for a boot without firmware. |

A value that CellGov does not know at the start is `unknown`. For example, the
firmware is `unknown` in each boot with `--firmware-dir`.

The build has these parts:

- `commit` and the commit of the source. A debug build and a build outside a git
  checkout have `commit unknown`.
- `changed files` if the source differed from that commit, or
  `changed files unknown` if the build could not tell. Only tracked files in
  the directories of the source count, tests included, so a changed guide does
  not.
- `release` or `debug`.
- `decrypt` if the build has that feature.

The head does not name the computer, the user, the processor model or a network
address. A command line can still have such a name if you typed it there and it
is no part of a path.

## A record

A record is one message of CellGov:

| Column | Contents |
| --- | --- |
| Time | The seconds between the start of the run and the write of the message, with six decimals. The host's monotonic clock gives it. It is host time and says nothing about the time of the guest. It fills 12 characters with spaces on the left, and a run longer than 99999 seconds makes it wider. |
| Level | One of the five levels below, filled with spaces to five characters. |
| Text | A source and the message. |

One space stands between two columns. The times never decrease from one record
to the next.

The source is the first word or the first two words of the text, up to a
colon: `elf:`, `boot run:`. Its words have only ASCII letters, digits, `_`, `-`
and `.`, and a space or the end of the line follows the colon. If a message
names no source, the log adds `debug:` at `DEBUG`, `trace:` at `TRACE` and
`boot:` at the other levels. So `mem[0x10000]: unmapped` becomes
`debug: mem[0x10000]: unmapped`. A message with no text has no source.

A message can have more than one line. Each further line starts with 13 spaces
and `|`, then a space and the line. An empty line ends at the `|`. Each line
after the head that does not start like this is a new record. A block that the command prints, such as the
profile of a run, is one record without the empty lines around it. Some
reports print each of their lines as a message of its own, for example the
instruction coverage.

## When the guest printed

A record says where the guest's text is in `TTY.log`, and never has the text:

```text
    3.118204 DEBUG guest: 143 bytes at 628 of TTY.log
```

The first number is the length of the text. The second one is its offset: the
number of bytes that the guest printed before it. An offset past the end of a
`TTY.log` that [was cut](#a-log-that-was-cut) is in one of its end files, or its
text is missing.

- One record takes all the text that the guest prints between two other
  messages. So a log has at most one such record more than it has other
  messages, also when the guest prints in a loop.
- Its time is the time of the first write of that text.
- The records name each byte of the guest's text one time, in order. The guest
  printed the text of a record after the message before the record, and before
  the message after it.
- CellGov writes the record at the next message or at the end of the boot. A
  killed boot loses the record of its last text. The bytes after the last record
  are that text.
- A `CellGov.log` that was cut, or that the host refused to write, can lack some
  of these records. The bytes that no record names are their text.
- A text that the host refused to write to `TTY.log` has no record.

## The end

The last record says how the run ended, and the host time that it took:

```text
   12.004512 INFO  run: ended, exit 10, guest fault, 6 steps, 12.0 s
```

| Text after `run: ended,` | The run |
| --- | --- |
| `exit 10, guest fault, 6 steps` | The command ended with this exit code, after a boot with this outcome and this number of steps. |
| `exit 1, error` | The command ended with an error. The error is an `ERROR` record. |
| `exit 101, panic` | A panic ended the command. |
| `Ctrl-C` | Ctrl-C ended the command. On Windows, Ctrl-Break does the same. |

The outcomes of `boot run` are `process exit`, `checkpoint`, `guest fault`,
`step cap`, `guest time overflow` and `lost wake response`. The outcome of
`dev repository-census` is `boot stopped`, and its end line says where the boot
stopped.

A panic is an `ERROR` record with its message, its thread and its source line:

```text
    0.031877 ERROR panic: thread 'main': no such region
             |   at apps/cellgov_cli/src/main.rs:80:5
```

If the boot goes on after a panic of another thread, the log has the panic and
later the usual end.

If the log [was cut](#a-log-that-was-cut), its last record is at the end of the
end file with the highest number.

A log with no last record belongs to a run that still goes on, that was killed or
that crashed, or to a file that the host refused. Ctrl-C also leaves no last
record if the host does not finish a write to the log in time: 250 ms for a
write that already runs, and 1 s with the last record.

If you close the console window on Windows, the last record is `Ctrl-C` or is
missing, because Windows does not wait for the write. If you close the terminal
on Unix, the run is killed.

## The levels

| Level | Meaning | Example |
| --- | --- | --- |
| `ERROR` | The boot or the command failed, or a thread panicked. | `outcome: FAULT at step 6`, or the error that ends the command |
| `WARN` | Something is not right, and the boot goes on. | `warning: base declares system version 03.4000, and the selected firmware 1.00 is older` |
| `INFO` | What each boot reports. | `steps: 1000000` |
| `DEBUG` | What a debug flag asked for, and where the guest's text is. | the bytes of `--dump-mem-boot`, the block of `--profile` |
| `TRACE` | The steps of the guest, from `--trace`. A step with a system call or a hypercall has a second record. | `[   6] u0 PC=0x00010234  raw=0x90030000  yr=Fault` |

A run that ends at the step cap of `--max-steps` has its outcome at `INFO`,
because the cap is a planned end. The end line of a census is at `INFO` for
each kind of stop.

The level says what a message means, and not on which stream the terminal shows
it. Some messages on stderr are no warnings:

- the output of `--prescan`, `CELLGOV_RUNGAME_PROFILE` and
  `CELLGOV_BOOT_TRACE_MEM`, at `DEBUG`. But `prescan: skipped` is a `WARN`,
  because the report is then missing;
- the `BENCH_` lines with the counters of a module's start, at `INFO`. But a
  `BENCH_` line that names the modules whose start failed is a `WARN`.

In a boot with firmware, a title that imports from a library that no firmware
module provides has a `WARN` for it, on stdout: a call to such an import reaches
no function. A boot without firmware has no such `WARN`. In both boots, an
`INFO` has the number of all the imports that reach no function.

Two firmware modules can export the same library name. A boot that loads both
keeps the library of the first module, and has an `INFO` for it. That choice is
CellGov's own: no test on a console shows which of the two an import gets.

A watch that does not record the calls to a NID of `CELLGOV_HLE_RETURN_WATCH` is
at `WARN`, and a NID that it watches is at `DEBUG`. The watch looks for its NIDs
only in the process that the boot starts. The log says nothing about them for a
process that this one starts.

## What may not be in a line

- **A control character.** It stands as an escape: `\r`, `\t`, `\x1b`,
  `\u{85}`. The two line separators of Unicode are escaped too. A backslash
  that the message has stays as it is.
- **A directory of the host, the name of its user, or the identity of a
  console.** The guide lists
  [what stands in their place](../guides/running.md#the-log-of-each-boot).
- **The ID of a title that is built beside its manifest.** It can be the name
  of a host directory. The head and the banner have the title's short name in
  its place, so the banner has the short name two times.
- **The guest's text as the guest prints it.** `TTY.log` has it. Two messages
  quote a short part of it: the outcome of a guest that ended its process has
  the last text that the guest wrote, and `--trace` has the readable part of a
  text that is not whole in guest memory. The log masks no console identity
  that is written as bytes in such a part.

## A log that was cut

`CellGov.log` and `TTY.log` each take 64 MiB. Then the log goes on in end files
of 8 MiB, such as `CellGov.end-000067108957.log`. Only the two newest end files of
a log stay, so what a log loses is between its first file and the older of them.

The number in the name of an end file is its offset: the number of bytes of the
log before the file, with at least 12 digits. The missing bytes also count. So
these rules hold for both logs, also after a killed boot:

- The end file with the higher number follows the other one with no gap.
- The number of missing bytes is the lower number minus the size of the first
  file. Nothing is missing if the two are equal.

These records say the same in `CellGov.log` and its end files:

```text
  812.550031 WARN  boot log: cut: this file has a limit of 67108864 bytes, and the end files have the next records
  979.120442 WARN  boot log: cut: 8388571 bytes are missing between CellGov.log and CellGov.end-000075497528.log
  980.004518 WARN  boot log: TTY.log is cut: it holds the first 67108864 bytes of the guest's text, and the end files hold the last ones
  991.730026 WARN  boot log: cut: 8388608 bytes are missing between TTY.log and TTY.end-000075497472.log
```

- The first one is the last record of a full `CellGov.log`. The file is longer
  than its limit by at most this record.
- The second one is the first record of an end file of `CellGov.log`, if bytes
  are missing.
- The other two are messages like any other. A new record gives the count each
  time that CellGov removes an end file of `TTY.log`.

A record is always whole in one file. A record longer than 8 MiB makes its end
file longer. The text of the guest in `TTY.log` has no records, so an end file of
it can start in the middle of a line.
