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

