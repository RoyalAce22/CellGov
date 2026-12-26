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

