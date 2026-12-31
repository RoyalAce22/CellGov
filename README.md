<p align="center">
  <img src="docs/artwork/cellgov-banner.svg" alt="CellGov" width="850">
</p>

[![CI](https://img.shields.io/github/actions/workflow/status/RoyalAce22/CellGov/ci.yml?branch=main&label=CI)](https://github.com/RoyalAce22/CellGov/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.89-orange.svg)](https://blog.rust-lang.org/2025/08/07/Rust-1.89.0/)

## What CellGov is

CellGov is the deterministic oracle for the static recompilation of
PS3 games. It is not the recompiler: it tells a recompiler what the
correct output is. It interprets PPU and SPU code and answers, byte
for byte, what a game produces under any legal schedule and which
synchronization a recompiled binary must preserve.
Each title runs on the firmware's own LV2 kernel, and CellGov answers
in the hypervisor's place. CellGov is set up to use a real PS3 as its
reference: every comparison names its source, console captures and
recorded RPCS3 observations alike, and where they disagree the console
decides.

One rule governs the design: no execution unit publishes
guest-visible state directly. Threads propose changes as effects;
the runtime is the only thing that applies them. Every result CellGov
records is a function of the inputs, bit-identical across hosts,
speeds, execution tiers and thread counts. The interpreter is the
oracle that every faster tier is checked against, and no result
depends on host time or on a per-title compatibility hack. The
workspace lints set `unsafe_code = "deny"`.

## Learn more

1. [docs/concepts/](docs/concepts/README.md) -- the shared
   vocabulary. Read first.
2. [docs/architecture/](docs/architecture/README.md) -- how the
   runtime works, one document per subsystem.

[docs/README.md](docs/README.md) maps everything else: the guides, the
command reference and the reference tables.

## Building

Developed on Windows; supported on Windows and Linux. Importing the
crates needs Rust 1.89 or newer, the workspace's `rust-version`;
`rust-toolchain.toml` pins the exact version CI lints with, and rustup
installs it on the first `cargo` command.

```bash
cargo build --workspace
cargo test --workspace
```

A default build contains no decryption; running retail firmware or
titles needs the `decrypt` feature:

```bash
cargo build --release -p cellgov_cli --features decrypt
```

A release build holds the home directory of the person who built it. Use
[this script](docs/guides/giving_away_a_build.md) to build a program for
someone else.

The [guides](docs/guides/) cover the key vault, installing firmware and
titles, and running a title.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE)
or the [MIT license](LICENSE-MIT), at your option. The contents of
[bridges/rpcs3-patch/](bridges/rpcs3-patch/README.md) are the one
exception: they are licensed GPL-2.0-only as modifications to RPCS3.
Nothing in that directory is compiled or linked into any CellGov
crate; CellGov invokes RPCS3 only as a separate process.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in CellGov by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions; a contribution under
`bridges/rpcs3-patch/` is GPL-2.0-only.

Copyright (c) 2026 Aidan Bennie / RoyalAce. See
[ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md) for the projects CellGov
builds on.

## Legal notice

CellGov is not affiliated with or endorsed by Sony Interactive
Entertainment. "PlayStation" and "PS3" are trademarks of their owners.

The repository contains no Sony firmware, keys, SDK material or game
data, and the default build contains no decryption. Users supply their
own dumps of hardware and software they own.
