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
with a name like `20261225-120626-345-p4242`: the UTC start time to the
millisecond, and the process id. The names sort by the start time.

| File | Contents |
| --- | --- |
| `TTY.log` | The bytes that the guest prints, unchanged. |
| `CellGov.log` | The CellGov version and commit, the start time, the command line, and each line that the command prints, up to the stop. The guest's text, the moving progress bar of a terminal and the message of a panic are not in it. |

The commit does not show uncommitted changes, and a debug build names no
commit. The command line can name a console identity, and the guest's text can
name the console. Do not commit a log.

CellGov writes both files while the boot runs, so a killed boot leaves its
text so far. A command that finds no title, firmware or executable to boot
leaves no log. Neither does a census that refuses its kernel, PUP, firmware
or `--dev-flash` tree.

A new boot keeps the last 10 runs, itself included, and removes the older
ones that ended. An older folder with no log goes only a day after its start,
because its boot may still be starting. A new boot removes only files that a
boot wrote. A file of your own in a run folder stays, and so does that folder.

Each file holds the first 64 MiB. `CellGov.log` says where it was cut, and a
boot that ends by itself then adds up to 64 KiB of its last lines. If
`TTY.log` is cut, `CellGov.log` says so. A folder that cannot be written gives
a warning, and the boot goes on.

| Flag | Effect |
| --- | --- |
| `--no-log` | Writes no log. |
| `--log-dir DIR` | Keeps the logs in `DIR`. |

`boot bench` and the other commands write no log.

