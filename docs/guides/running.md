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

`boot run` and `dev repository-census` write a log of each boot to a folder of
its own in `vfs/log/`. The folder has a name like
`20261225T120626.345Z-TEST00000-fw4.93-p4242`: the start time in UTC, the title,
the firmware and the process ID. `latest.txt` has the name of the newest one.

| File | Contents |
| --- | --- |
| `timeline.log` | All of the below in one order. If a boot fails, open this first. |
| `cellgov.log` | What CellGov did. |
| `kernel.tty` | What LV2 printed, byte for byte. |
| `game.tty` | What the guest's processes printed, byte for byte. |

[Boot logs](../reference/boot_log.md) says how to read them.

| Flag | Effect |
| --- | --- |
| `--log-level LEVEL` | Sets the lowest level of CellGov's messages in the log: `fatal`, `error`, `warn`, `info`, `debug` or `trace`. The default is `info`. |
| `--log-dir DIR` | Keeps the logs in `DIR`. |
| `--no-log` | Writes no log. |

`boot run` runs a game on CellGov's own LV2, and `dev repository-census` runs the
real kernel with no game of your choice. A timeline with both is not possible
yet: the real kernel must first be able to start a chosen title.

To send a log to another person, put its files into one. This takes the newest
run:

```console
$ cellgov log share --output boot.tar.gz
```

A log can contain guest text, and a real MAC address if one was passed with
`--console-identity`. Do not commit a log.

CellGov keeps the last 10 runs, and it compresses the large files of older ones.
Open a `.gz` file with a program such as 7-Zip, or run `gzip -d game.tty.gz`.
