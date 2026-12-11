# Keys

Every path that decrypts needs a build with the `decrypt` feature
(`cargo build --release -p cellgov_cli --features decrypt`). The flags
of each `keys` command are in the [CLI reference](../cli/keys.md).

CellGov ships no key values. Every decrypt path reads an
operator-supplied key vault, loaded once per process on the first
SCE-wrapped image, and a run with no vault refuses that image by
name. Supply the vault one of two ways:

```bash
CELLGOV_KEYS=<file-or-dir> target/release/cellgov boot run --title <name>   # used in place
cargo run --release -p cellgov_cli -- keys import <file-or-dir>            # normalized into vfs/.cellgov/keys/keys.toml
```

An import under a non-default root (`keys import --output <root>`) is
read back by a run that names the matching `--vfs-root <root>/dev_hdd0`.

`keys show` prints the vault's inventory and what a decrypt would
still be missing; `keys remove` deletes the imported vault. The
import reads these forms:

- `keys.toml`: CellGov's own schema, what `keys import` writes.
- scetool-style `[keyset]` files: `type` / `self_type` / `revision`
  (`version` for an LV2 or LV1 keyset) plus `erk` or `key` and `riv`
  or `iv` per block.
- `name: HEX` and `name = HEX` lines, and pasted key tables, one key
  per row.
- Per-key files named `app-key-0A` / `app-iv-0A` / `npdrm-...` /
  `lv2-key-3.60-3.61` / `pkg-key` / `pup-hmac`, holding hex text or
  the raw bytes.

A SELF keyset is one of four classes: `app` and `npdrm` keysets are
labeled by key revision, and `lv2` and `lv1` keysets, which open the
stored LV2 kernels and hypervisors, by the firmware versions they
cover. `firmware kernels`
refreshes `vfs/.cellgov/firmware-kernel-coverage.json` with one row per
archive firmware version. Each row distinguishes not installed, kernel
not unpacked with its reason, missing key with its name, and decrypted;
read and decrypt failures remain separate states.

Reading the loose forms is best effort; `keys show` lists whatever
the import could not place, and `keys.toml` is the exact form to fall
back on. Vault files are gitignored and never vendored.

