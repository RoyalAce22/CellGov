# Installing firmware and titles

Installing SCE-wrapped content needs the `decrypt` feature and a key
vault ([keys.md](keys.md)). The flags of each command are in the CLI
reference pages for [title](../cli/title.md) and
[firmware](../cli/firmware.md). Checking a whole set of PUPs against
the archive is [firmware_inputs.md](firmware_inputs.md).

Titles install from your own dumps:

```bash
cargo run --release -p cellgov_cli --features decrypt -- title install <disc>.iso
cargo run --release -p cellgov_cli --features decrypt -- title install <title>.pkg --rap <title>.rap
```

A disc image must be a decrypted dump of a disc you own. It lands
under `vfs/dev_bdvd/<title-id>/`, a PSN package under
`vfs/dev_hdd0/game/<title-id>/`, each with an install record.

**A disc image needs no separate firmware.** The install registers the
disc's own `PS3_UPDATE/PS3UPDAT.PUP` as a `vfs/firmware/<version>/`
entry and records the version on the title; `boot run` boots the disc
on it by default, so the disc runs on the system software it was
certified against. `--no-firmware` skips this. Every committed result
is taken at firmware 4.93 whatever the title shipped with, so the
bench needs 4.93 installed beside it.

**A PSN package needs firmware installed by hand.** Its `PARAM.SFO`
declares the lowest system software it runs on; `title show` prints
that floor as `needs fw` (`system_ver` in `--format json`):

```bash
target/release/cellgov title show <title-id>
```

Install that version or the latest `PS3UPDAT.PUP` from
[playstation.com](https://www.playstation.com/en-us/support/hardware/ps3/system-software/).
The floor is what the title needs to boot; every committed result is
taken at 4.93, the latest:

```bash
cargo run --release -p cellgov_cli --features decrypt -- firmware install /path/to/PS3UPDAT.PUP
```

The install writes per-module SELFs under
`vfs/firmware/<version>/dev_flash/` (gitignored; firmware bytes are
never vendored); they stay encrypted on disk and decrypt at boot. The
files of `/dev_flash3` go beside them, into `dev_flash3/`. A version that
was installed without that directory gets it from a second install with
`--force`, which replaces the whole version. With
several firmwares installed, `boot run --fw <version>` picks one, and
a boot below the title's floor warns.

A title becomes bootable once it has a manifest
under [title_manifests/](../../title_manifests/manifest_template.README.md);
`cellgov dev gen-manifest --title-id <id>` writes the stub from the
install record.

