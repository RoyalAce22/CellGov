# The format of a boot log

`boot run` and `dev repository-census` write two logs of their messages for each
boot, `CellGov.log` and `debug.log`. Both have the form on this page.

- `debug.log` has each message, with all of its lines.
- `CellGov.log` has the messages at `INFO`, `WARN` and `ERROR`. If a message has
  more lines, it has only the first one, and `(97 more lines in debug.log)` at
  its end.

A script reads `debug.log`, because `CellGov.log` lacks the details.
[The guide on running](../guides/running.md#the-log-of-each-boot) says where
the file is and how to turn it off. This page describes its lines, for a
person who reads a log and for a script that takes one apart.

```text
CellGov log, format 3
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
number of the log format, which is 3. The number changes when a script that
reads the old format can no longer read the new one:

- Format 1 did not mark the [bytes of guest memory](#bytes-of-guest-memory).
- Format 2 had no `debug.log`, and `CellGov.log` had each message.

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
`debug: mem[0x10000]: unmapped`.

A message can have more than one line. Each further line starts with 13 spaces
and `|`, then a space and the line. An empty line ends at the `|`. Each line
after the head that does not start like this is a new record. A block that the command prints, such as the
profile of a run, is one record without the empty lines around it. A message with no
text has no record.

## Bytes of guest memory

Some messages show bytes of the guest's memory, for example a dump at a fault or
the word of an instruction. The log marks each such part, and the terminal
shows it with no mark:

```text
   12.004410 ERROR outcome: FAULT at step 6: PROGRAM_INTERRUPT illegal at SRR0=0x00010234 (raw=<bytes 4: 0x7e800400>)
             |   register pointers:
             |     [r3=0x0000000000010234 (main)]: <bytes 16: 7e 80 04 00 38 60 00 00 60 00 00 00 60 00 00 00>
             |   last 1 PCs:
             |     0x00010234  raw=<bytes 4: 0x7e800400>  Mcrxr
```

The number is the count of guest bytes that the part shows, and the first `>`
ends the part. A `>` in the shown text is `\x3e`. If another text of a message
has the form of a mark, its `<` is `\x3c`. A mark is always in one line.

Registers, addresses, the names of instructions and the return addresses of a
stack walk have no mark. A stack walk also reads words that are no return
address. Each one that is not zero has a mark.

The warning of the first LV2 host invariant break can have a string from guest
memory at an unknown place in it. The mark goes around all the text after the
name of the site, and its number is the length of that text. Each row of
`--state-hash-census` also has a mark, because it shows whole vector registers.

## When the guest printed

A record of `debug.log` says where the guest's text is in `TTY.log`, and never has the text:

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
- A `debug.log` that was cut, or that the host refused to write, can lack some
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
`dev repository-census` is `boot stopped`, and its `Stopped:` record says why the
boot stopped.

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

If the host refuses `debug.log` only, `CellGov.log` goes on, and it can have the
last record. It has one `WARN` with the error of the host:

```text
    9.400127 WARN  boot log: debug.log: <the error>; the boot goes on without it
```

If you close the console window on Windows, the last record is `Ctrl-C` or is
missing, because Windows does not wait for the write. If you close the terminal
on Unix, the run is killed.

## What a boot lacked

Two forms of text say that a boot could not go on, or went on without something:

| Text | Meaning |
| --- | --- |
| `not modelled: <the thing>` | CellGov does not have this part of the console yet. |
| `not provided: <the thing>` | The run needs a file or an option, which stands in parentheses. |

A boot that goes on has the text in a `WARN`, and a boot that stops there has it
in an `ERROR` after `Stopped:`. The first letter can be a capital, so a search
ignores the case:

```text
   88.144583 WARN  storage: Not modelled: the files of /dev_flash2 (the volume is empty)
   88.144847 ERROR storage: Stopped: not provided: an image of region 3 of storage device 4 (--empty-dev-flash2)
```

The records of `debug.log` after a stop have its details, one for each: the
hypercall or the access, and the state of each hardware thread.

## The levels

| Level | Meaning | Example |
| --- | --- | --- |
| `ERROR` | The boot or the command failed, or a thread panicked. | `outcome: FAULT at step 6`, or the error that ends the command |
| `WARN` | Something is not right, and the boot goes on. | `warning: base declares system version 03.4000, and the selected firmware 1.00 is older` |
| `INFO` | What each boot reports. | `steps: 1000000` |
| `DEBUG` | The details, what a debug flag asked for, and where the guest's text is. | the state of a thread at a stop, the block of `--profile` |
| `TRACE` | The steps of the guest, from `--trace`. A step with a system call or a hypercall has a second record. | `[   6] u0 PC=0x00010234  raw=<bytes 4: 0x90030000>  yr=Fault` |

A run that ends at the step cap of `--max-steps` has its outcome at `INFO`,
because the cap is a planned end. The stop of a census at its cap is at `INFO`
too. The error after it says that such a census gives no rows.

The level says what a message means, and not on which stream the terminal shows
it. Some messages on stderr are no warnings:

- the output of `--prescan`, `CELLGOV_RUNGAME_PROFILE` and
  `CELLGOV_BOOT_TRACE_MEM`, at `DEBUG`. But `prescan: skipped` is a `WARN`,
  because the report is then missing;
- the `BENCH_` lines with the counters of a module's start, at `DEBUG`. But a
  `BENCH_` line that names the modules whose start failed is a `WARN`.

In a boot with firmware, a title that imports from a library that no firmware
module provides has a `WARN` for it, on stdout: a call to such an import reaches
no function. A boot without firmware has no such `WARN`. In both boots, an
`INFO` has the number of all the imports that reach no function.

Two firmware modules can export the same library name. A boot that loads both
keeps the library of the first module, and has a `DEBUG` for it. That choice is
CellGov's own: no test on a console shows which of the two an import gets.

A watch that does not record the calls to a NID of `CELLGOV_HLE_RETURN_WATCH` is
at `WARN`, and a NID that it watches is at `DEBUG`. The watch looks for its NIDs
only in the process that the boot starts. If the guest starts a process, a `WARN`
says that the watch records no call in it.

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
  text that is not whole in guest memory. Both parts have
  [the mark of guest memory](#bytes-of-guest-memory). The log masks no console
  identity that is written as bytes in such a part.

## A log that was cut

`CellGov.log`, `debug.log` and `TTY.log` each take 64 MiB. Then the log goes on in end files
of 8 MiB, such as `debug.end-000067108957.log`. Only the two newest end files of
a log stay, so what a log loses is between its first file and the older of them.

The number in the name of an end file is its offset: the number of bytes of the
log before the file, with at least 12 digits. The missing bytes also count. So
these rules hold for each log, also after a killed boot:

- The end file with the higher number follows the other one with no gap.
- The number of missing bytes is the lower number minus the size of the first
  file. Nothing is missing if the two are equal.

These records say the same in `debug.log` and its end files. `CellGov.log` has
such records of its own:

```text
  812.550031 WARN  boot log: cut: this file has a limit of 67108864 bytes, and the end files have the next records
  979.120442 WARN  boot log: cut: 8388571 bytes are missing between debug.log and debug.end-000075497528.log
  980.004518 WARN  boot log: TTY.log is cut: it holds the first 67108864 bytes of the guest's text, and the end files hold the last ones
  991.730026 WARN  boot log: cut: 8388608 bytes are missing between TTY.log and TTY.end-000075497472.log
```

- The first one is the last record of a full `debug.log`. The file is longer
  than its limit by at most this record.
- The second one is the first record of an end file of `debug.log`, if bytes
  are missing.
- The other two are messages like any other. A new record gives the count each
  time that CellGov removes an end file of `TTY.log`.

A record is always whole in one file. A record longer than 8 MiB makes its end
file longer. The text of the guest in `TTY.log` has no records, so an end file of
it can start in the middle of a line.

## The copy for another person

[`cellgov log share`](../cli/log.md) makes one text file of a run, with
`debug.log` and then the guest's text. It takes only a log of format 3.

```text
CellGov shared copy of a boot log, format 1
It is for another person, and it does not have all of the log.
run       20261225T203718.454Z-TEST00000-fw1.00-p4242
masked    <mac> (1), a MAC address
left out  dumps of guest memory (3), 24 bytes
---
== debug.log
CellGov log, format 3
...
== TTY.log: the offset of each line, and the guest's text
         0 | network: <mac>
```

The head has a line for each kind of text that the copy does not have, with its
count in parentheses. A text such as `<mac>` that the guest printed itself also
counts. The head also says if the log has no last record.

| In the log | In the copy |
| --- | --- |
| Bytes of guest memory | `<bytes 16: left out>` |
| A user name of your computer, or of a user below `home` in the PS3 VFS root | `<user>` |
| An identifier after `IDPS` or `PSID` | `<id>` |
| A MAC address | `<mac>` |
| An IPv4 address in the guest's text | `<host>` |
| The rest of a line of the guest after `IDPS`, `PSID` or `MAC`, if it has a digit | `<id>` |
| A number or a row of numbers that can be an identifier, in the forms below | `<hex>` |
| A color or another control sequence of a terminal | a space |
| A line with other control characters, or with bytes that are no UTF-8 text | `<line of 20 bytes: left out>` |
| A line of the guest with more than 8 KiB | the same |
| A half line of the guest beside missing text | the same |
| A last line of the guest with no line end, if the log has no last record, the host refused a part of the text, or a file with a later part is gone | the same |
| A line in which a user name is a part of an identifier or of the word for one, or has one of them in it | the same |

These numbers can be an identifier, also with `0x` before them:

- six or more numbers of two hexadecimal digits in a row, such as
  `02 11 22 33 44 55`;
- six or more numbers of one or two hexadecimal digits with colons between
  them, such as `2:11:22:33:4:55`;
- twelve or more numbers of one or two hexadecimal digits in a row;
- twelve or more numbers from 0 to 255 in a list with commas;
- in the guest's text, one number of 12 hexadecimal digits;
- in the guest's text, 32 hexadecimal digits or more, in one number or in a row
  of numbers with the same length;
- in the guest's text, 20 hexadecimal digits or more, in one number or in a row
  of numbers that do not all have the same length, if one of them has 8 digits
  or more;
- in the guest's text, a MAC address in the form `0211.2233.4455` or
  `021122-334455`, also with one of the marks `.`, `-` and `:` for the other;
- in `debug.log`, a number of 32 hexadecimal digits. A longer one is the hash
  of a file.

Numbers are in a row if at most three spaces, tabs, commas, colons, semicolons
or hyphens stand between them. They are also in a row if the same mark of at
most four bytes stands between each two of them, such as the dot in
`02.11.22.33.44.55`.

A dump that the guest prints can show the same bytes as letters after the
numbers. So the `<hex>` for numbers with 16 digits or more also stands for the
rest of the guest's line, if two spaces, a tab or a `|` follow the numbers.

Registers and addresses stay, so a register can still show a part of an
identifier that the guest had in it.

Each other byte of the guest's text that is no printable ASCII stands as `\x`
and two digits, as on the terminal. The number before a line is its offset in
the guest's text, so the `guest:` records still lead to it.
