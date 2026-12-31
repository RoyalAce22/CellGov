# Running

A title boots once its firmware is installed and it has a manifest
([installing.md](installing.md)). The flags of each command are in the
CLI reference pages for [boot](../cli/boot.md) and [dev](../cli/dev.md).

```bash
cargo build --release -p cellgov_cli --features decrypt
target/release/cellgov boot run --title <name>     # boot to the manifest's checkpoint
target/release/cellgov boot bench --title <name>   # boot a run set, check the committed anchor
target/release/cellgov dev prx-imports <path>      # inspect a PRX / SPRX / EBOOT
target/release/cellgov --help                     # the full surface
```

`boot run` reads the firmware install record to find the installed
firmware; `--firmware-dir DIR` overrides it and
`CELLGOV_NO_FIRMWARE_DIR=1` boots with none at all. With no firmware
installed and no override, the boot is refused rather than run.

## Boot the LV2 kernel

`dev repository-census` boots the kernel of an installed firmware from its
entry, with no title, until the first thing that CellGov does not model.
It writes the table of the kernel's repository reads into the
`--output-dir` directory. `<pup-sha256>` is the PUP's SHA-256 in
`docs/reference/lv2/tables/pup.tsv`:

```bash
target/release/cellgov dev repository-census vfs/firmware/4.93/core_os/lv2_kernel.self \
  --fw 4.93 --pup-sha256 <pup-sha256> \
  --output-dir <scratch-directory> --dev-flash vfs/firmware/4.93/dev_flash
```

## What the guest prints

`boot run` and `dev repository-census` show the guest's text while they
run. Each line goes to stderr after the prefix `guest: `. A tab and each
printable ASCII character show as they are, and each other byte shows as
`\x` and two hex digits. In a kernel boot, the text is what the kernel
sends to the hypervisor's console.

| Flag | Effect |
| --- | --- |
| `--no-guest-output` | Shows none of the text. |
| `--quiet` | Shows neither the text nor the progress. |
| `--guest-output FILE` | Writes the bytes unchanged to `FILE`, also when the text is not shown. |

The report of a `boot run` that ends in a process exit still quotes the
last write. `boot bench` shows and saves no guest text.

The text can name the console that the guest runs on. Do not commit it.

## The log of each boot

`boot run` and `dev repository-census` keep a log of each boot, also with
`--quiet`. The logs are in the folder `log/` of the directory that encloses
the PS3 VFS root, which is `vfs/log/` by default. Each boot gets a folder
with a name like `20261225T120626.345Z-TEST00000-fw4.93-p4242`:

- the start time in UTC, to the millisecond, so the names sort by it;
- the title ID, or `lv2-kernel` for a census. A title without an ID has its
  short name here;
- `fw` and the firmware version. It is `fwnone` for a boot without firmware and
  `fwunknown` for a boot with `--firmware-dir`;
- the process ID.

The title and the firmware have at most 40 characters together. They keep ASCII
letters, digits, `.`, `_` and `-`, and one `_` stands in place of other
characters, so `My Game: II` is `My_Game_II`.

The file `latest.txt` in the log folder has the folder name of the newest run. If
two boots run at once, that is the one that started last.

| File | Contents |
| --- | --- |
| `TTY.log` | The bytes that the guest prints, unchanged. |
| `CellGov.log` | The log to open first. A head with the CellGov build, the start time, the kind of host, the command line, the title and the firmware. Then one line for each message at `INFO`, `WARN` and `ERROR`, up to the stop. The last line says how the run ended. |
| `debug.log` | The same head, and then each message that the command prints with all of its lines, the details at `DEBUG` too. The moving progress bar of a terminal is not in it, and neither is the guest's text, except for the last text of a guest that ended its process and what `--trace` quotes. |

`CellGov.log` says in a few lines what the boot did, what it lacked and where it
stopped. For the details behind a line, find the same time in `debug.log`. Two
forms of message say what a boot lacked, and you can search for them:

- `Not modelled:` names a part of the console that CellGov does not have yet;
- `not provided:` names a file or an option that the run needs, such as
  `not provided: an image of region 2 of storage device 4 (--dev-flash)`.

Each message has the time since the start of the run and a level such as `INFO`
or `ERROR`. The terminal shows neither. When the guest prints, `debug.log` gets a
record such as
`guest: 143 bytes at 628 of TTY.log`, so you can see which messages came before
the text and which came after it.
[The format of a boot log](../reference/boot_log.md) describes the head and the
records.

The head says `changed files` if the program was built from source that differed
from its commit. A debug build names no commit.

Both hide the directories of your computer, your user name and the
identity of a console. The terminal still shows them.

| In the line | In the log |
| --- | --- |
| A path below the directory that encloses the PS3 VFS root | `<vfs>/` and the part below it |
| A path below the working directory | `<cwd>/` and the part below it |
| A path below the temporary directory | `<tmp>/` and the part below it |
| A path below your home directory, also a relative one | `<home>/` and the part below it |
| Any other absolute path | `<path>/` and the last name |
| A relative path that leaves the working directory, such as `../games/x.iso` | `<path>/` and the last name |
| The name of your home directory or of your account, in any other place | `<user>` |
| The path of the program | `cellgov` |
| The value of `--console-identity` | `<console-identity>` |
| Another MAC address | `<mac>` |
| A console identifier after the word `IDPS` or `PSID` | `<id>` |

If a path is below more than one of these directories, the longest one gives
the label. A directory that is the root of a drive, of a network share or of a
Unix host gives no label, so a path below it is any other absolute path.

A title that is built beside its manifest can have the name of the manifest's
directory as its ID. The head and the banner in the log have the short
name of such a title in the place of the ID.

Your user name is hidden where it is a whole word, in upper or lower case. If
your user name is also a common word, such as `boot`, that word is `<user>` in
each message, and the log is harder to read. A letter, a digit or an underscore
beside the name makes another word, so the log keeps `ada2` and `ada_saves` of
the user `ada`.

Any other relative path and a guest path such as `/dev_hdd0/game` stay as they
are. A path of your computer that starts like a guest path, with `/dev_`,
`/app_home` or `/host_root`, stays too.

A line does not say where a path with a space ends, so the log can also hide
words that follow a path. For the same reason, the log can keep the name of a
directory that looks like the end of a path, such as `games a=b`, or
`Zelda: Link` on a Unix host. It hides such a name in a path that you or the
title's manifest gave to CellGov, and in a path to a file of the same
directory.

`TTY.log` is not masked, and neither is a file that you ask for, such as an
observation or a state trace. The guest's text can name the console, and
`debug.log` can hold bytes of the title or of the firmware. Do not commit a log
or send it to anyone.

To send a log to another person, make a copy of it:

```console
$ cellgov log share --output boot.txt
```

This copies the newest run. To copy another one, give its folder name before
`--output`. With `--log-dir`, the command looks for runs in that directory. The
log itself does not change.

The copy is one text file with the messages of `debug.log` and then the guest's text. It masks
user names and what can be an identifier or an address of a console. It leaves
out each dump of guest memory and each line that CellGov cannot check. Its head
lists what was taken out.
[The format page](../reference/boot_log.md#the-copy-for-another-person) has all
of the rules.

No filter finds everything. For example, the guest can print a name that CellGov
does not know, or an identifier in several lines. Read the copy before you send
it.

A run of an older CellGov cannot be copied, because its log does not mark the
bytes of guest memory or has no `debug.log`. Boot again, and copy the new run.

CellGov writes the files while the boot runs, so a killed boot leaves its
text so far. The last line of the messages, such as
`run: ended, exit 10, guest fault, 6 steps, 12.0 s`, is there after a normal
end, an error, a panic and Ctrl-C. A log without it belongs to a killed run, or
to one that still goes on.

A command that finds no title, firmware or executable to boot leaves no log.
Neither does a census that refuses its kernel, PUP, firmware or `--dev-flash`
tree.

A new boot keeps the last 10 runs, itself included, and removes the older
ones that ended. Runs of an older CellGov count too, whose folders have names
like `20261225-120626-345-p4242`. An older folder with no log goes only a day
after its start, because its boot may still be starting. A new boot removes
only files that a boot wrote. A file of your own in a run folder stays, and so
does that folder.

Each file holds the first 64 MiB of its text. The text then goes on in end files
of 8 MiB, with names like `TTY.end-000067108864.log` and
`debug.end-000067108957.log`. The boot keeps the two newest end files of each
log and removes the older ones, so you find 8 to 16 MiB of the last text of a
long boot. This also holds for a killed boot. All files of a run together take
about 240 MiB at most, or more if one message is longer than 8 MiB.

To find what came before a failure, open the end file with the highest number.
The number is the offset of the file's first byte in the whole text. If the lower
of the two numbers is more than the size of `TTY.log` or `debug.log`, the
difference is the number of bytes that are missing between the two files. The
newest messages also say so.

While a boot runs, it compresses the logs of the older runs, so a file such as
`TTY.log` becomes `TTY.log.gz`. These files stay plain:

- the files of a run that still goes on;
- the files of the newest run that ended;
- a file of at most 64 KiB.

To read a `.gz` file, open it with a program such as 7-Zip, or run
`gzip -d TTY.log.gz`, which puts the plain file in its place. Compression goes on
beside the boot and stops when the boot ends. The next boot then goes on with it.
A boot that ends during the work can leave a file that ends in `.gz.part`. The
log beside it is whole, and a later boot removes the part.

A folder that cannot be written gives a warning, and the boot goes on.

| Flag | Effect |
| --- | --- |
| `--no-log` | Writes no log. |
| `--log-dir DIR` | Keeps the logs in `DIR`. |

`boot bench` and the other commands write no log.

