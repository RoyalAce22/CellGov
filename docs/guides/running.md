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
- the title ID, or `lv2-kernel` for a census. A title built beside its manifest
  has its short name here;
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
| `kernel.tty` | The bytes that LV2 prints, unchanged. |
| `game.tty` | The bytes that the guest's processes print, unchanged. |
| `cellgov.log` | A head with the CellGov build, the start time, the duration, the kind of host, the command line, the title and the firmware. Then the messages of CellGov at `INFO`, `WARN`, `ERROR` and `FATAL`. |
| `timeline.log` | The log to open first. The same head and messages, and each line of the guest's text in its place among them. |

Two forms of message say what a boot lacked, and you can search for them:

- `not modelled:` names a part of the console that CellGov does not have yet;
- `not provided:` names a file that the run needs, and the option that gives it,
  such as `not provided: /dev_flash (needs: --dev-flash)`.

Each message has the number of steps before it and a level such as `INFO` or
`FATAL`. The terminal shows neither, and it also shows the details that the log
leaves out. A dump of guest memory goes to one more file, `memory.log`.
[Boot logs](../reference/boot_log.md) explains the lines.

The head says `changed files` if the program was built from source that differed
from its commit. A debug build names no commit.

A log has a path of your computer relative to the folder of the run, or from
your home folder as `~`. A path below neither one stays whole.

To send a log to another person, put its files into one:

```console
$ cellgov log share --output boot.tar.gz
```

This takes the newest run. To take another one, give its folder name before
`--output`. With `--log-dir`, the command looks for runs in that directory.
`memory.log` stays out, and a run of an older CellGov is refused.

A log can contain guest text, and a real MAC address if one was passed with
`--console-identity`. Do not commit a log.

CellGov writes the files while the boot runs, so a killed boot leaves its
text so far. The line that says how the run ended, such as
`run: ended, exit 10, guest fault, 6 steps`, is there after a normal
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
of 8 MiB, with names like `game.end-000067108864.tty` and
`timeline.end-000067108957.log`. The boot keeps the two newest end files of each
log and removes the older ones, so you find 8 to 16 MiB of the last text of a
long boot. This also holds for a killed boot. Each of the logs takes about 80 MiB
at most, or more if one message is longer than 8 MiB.

To find what came before a failure, open the end file with the highest number.
The number is the offset of the file's first byte in the whole text. The newest
messages say how many bytes are missing between the first file and the end files.

While a boot runs, it compresses the logs of the older runs, so a file such as
`game.tty` becomes `game.tty.gz`. These files stay plain:

- the files of a run that still goes on;
- the files of the newest run that ended;
- a file of at most 64 KiB.

To read a `.gz` file, open it with a program such as 7-Zip, or run
`gzip -d game.tty.gz`, which puts the plain file in its place. Compression goes on
beside the boot and stops when the boot ends. The next boot then goes on with it.
A boot that ends during the work can leave a file that ends in `.gz.part`. The
log beside it is whole, and a later boot removes the part.

A folder that cannot be written gives a warning, and the boot goes on.

| Flag | Effect |
| --- | --- |
| `--no-log` | Writes no log. |
| `--log-dir DIR` | Keeps the logs in `DIR`. |

`boot bench` and the other commands write no log.

