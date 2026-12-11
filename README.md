<p align="center">
  <img src="docs/artwork/cellgov-banner.svg" alt="CellGov" width="850">
</p>

[![CI](https://img.shields.io/github/actions/workflow/status/RoyalAce22/CellGov/ci.yml?branch=main&label=CI)](https://github.com/RoyalAce22/CellGov/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.89-orange.svg)](https://blog.rust-lang.org/2025/08/07/Rust-1.89.0/)

CellGov is the deterministic oracle for the static recompilation of
PS3 games. It is not the recompiler: it tells a recompiler what the
correct output is. It interprets PPU and SPU code and answers, byte
for byte, what a game produces under any legal schedule and which
synchronization a recompiled binary must preserve.
Each title runs on the firmware's own LV2 kernel, and CellGov answers
in the hypervisor's place.

CellGov is set up to use a real PS3 as its reference. Every
comparison names its source, console captures and recorded RPCS3
observations alike, and where they disagree the console decides.

One rule governs the design: no execution unit publishes
guest-visible state directly. Threads propose changes as effects;
the runtime is the only thing that applies them. Every result CellGov
records is a function of the inputs, bit-identical across hosts,
speeds, execution tiers and thread counts. The interpreter is the oracle that every
faster tier is checked against, and no result depends on host time or
on a per-title compatibility hack. The workspace lints set
`unsafe_code = "deny"`.

## Hardware evidence

Some of CellGov's behaviour is checked against a real console, and
the claim that rests on that check is narrow.

- **Profiles, not machines.** CellGov's hardware evidence comes from
  the console profiles in
  [tests/micro/console_profiles.toml](tests/micro/console_profiles.toml).
  A profile names a hardware class: board family, kernel, system
  software, custom firmware and Cobra version. The PS3 runner never
  reads a unit identifier, so it cannot pin one machine and does not
  try.
- **One profile today.** The reference profile is a PlayStation 3
  slim of the CECH-20xx / DYN-001 board family (NOR flash), CEX
  kernel, system software **4.93**, **EvilNAT 4.93 PEX** with Cobra
  8.5. The console behind it is a CECH-2001A converted from official
  firmware 4.93 and managed through webMAN MOD. Each capture records
  the webMAN version; it is not part of the profile.
- **Every hardware result names its profile.** A capture lives under
  `tests/micro/<subsystem>/<name>/ps3/<profile>/` (for one case of a family,
  `ps3/<profile>/<case ID>/` in the family directory) with its
  provenance. Captures under different profiles are not assumed
  comparable.
- **Nothing broader.** CellGov does not claim, and will not claim, to
  have tested or to test every game on every system-software version
  on every PS3 generation (fat, slim, super-slim), NAND consoles, DEX
  kernels, or other custom firmwares. A new profile widens the
  evidence by exactly its class and no further.
- **Off-profile results carry no hardware evidence.** CellGov composes
  any installed firmware with any title. A result on a firmware no
  profile runs, or on a title nobody ran on a profiled console, has
  no hardware evidence behind it.
- **No console identifiers.** A console's identifying values (IDPS,
  PSID, MAC address, CID, board ids, root keys, flash and EEPROM
  dumps) are private. They appear nowhere in the repository, and a
  profile has no field for them.

## Documentation

[docs/README.md](docs/README.md) is the map of the documentation:
what each part holds and who reads it. The reading path:

1. [docs/concepts/](docs/concepts/README.md) -- the shared
   vocabulary. Read first.
2. [docs/architecture/](docs/architecture/README.md) -- how the
   runtime works, one document per subsystem.
3. [docs/cli/](docs/cli/README.md) -- the generated command reference.

Outside `docs/`:

- [title_manifests/](title_manifests/manifest_template.README.md) --
  the title registry: one manifest per title.

## Building

Developed on Windows; supported on Windows and Linux.

Importing the crates needs Rust 1.89 or newer, the workspace's
`rust-version`. Working in the repository needs nothing chosen:
`rust-toolchain.toml` pins the exact version CI lints with, and
rustup installs it on the first `cargo` command.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
```

CI runs those on both platforms and additionally the release tests with
`--features cellgov_cli/decrypt`, both test runs through `cargo-nextest`
with a per-test timeout. Both include the bounded fuzz smoke set
(`cellgov dev fuzz smoke`). On Linux, CI also tests `cellgov_compare`
with `--no-default-features`. A weekly
workflow runs the `cargo fuzz` targets over the ELF, PRX and SPU image
parsers from [fuzz/](fuzz/README.md) on a nightly toolchain.

The workspace has no
runtime dependency on RPCS3. `cellgov_compare` gates its RPCS3
process-spawning runner behind the default-on `rpcs3-runner`
feature; importers that want only the `Observation` schema and the
comparison functions build with `default-features = false`.

A default build contains no decryption. SCE/SELF, PKG, and PUP
decryption -- every path that consumes a key -- sits behind the
default-off `decrypt` feature of `cellgov_install` and
`cellgov_cli`. Without it the tools parse containers and boot
plaintext ELFs; an input whose header shows an SCE wrapper is
refused with a message naming the missing feature. Installed
firmware and titles stay SCE-wrapped on disk, so booting installed
content needs it:

```bash
cargo build --release -p cellgov_cli --features decrypt
```

Running retail firmware or titles, the project's main purpose,
always needs the `decrypt` feature. The default build serves
library consumers, plaintext guests such as homebrew and
microtests, and CI; it does not run retail content.

The other features (`installed-*-tests`, `*-dumps`, `*-microtests`)
select test suites that read local dumps or built fixtures. None is needed to build, and `--all-features`
fails without those assets.

The [guides](docs/guides/) cover the key vault
([keys.md](docs/guides/keys.md)), installing firmware and titles
([installing.md](docs/guides/installing.md)), and booting a title
([running.md](docs/guides/running.md)).

## Testing

Assertions run against structured trace records and state hashes,
never against text logs. Suites that need local PS3 data (a
firmware image, an owned title dump, compiled micro-test ELFs) sit
behind cargo features rather than environment variables: with the
feature off the target is not built; with it on, a missing fixture
is a hard error. Nothing skips silently, so `cargo test` on a fresh
clone reports green only for gates that ran. An external-data feature whose
inputs are SCE-wrapped implies `decrypt`; the decrypt pipeline's own
synthetic-fixture tests run with
`cargo test -p cellgov_install --features decrypt`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  http://opensource.org/licenses/MIT)

at your option.

One directory is excepted. The contents of
[bridges/rpcs3-patch/](bridges/rpcs3-patch/README.md) are licensed
GPL-2.0-only as modifications to RPCS3, and the dual license above does
not apply there. Nothing in that directory is compiled or linked into
any CellGov crate; CellGov invokes RPCS3 only as a separate process.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in CellGov by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions. Contributions under
`bridges/rpcs3-patch/` are the exception: they are GPL-2.0-only, on the
same terms as the rest of that directory.

Copyright (c) 2026 Aidan Bennie / RoyalAce. See
[ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md) for the projects CellGov
builds on.
