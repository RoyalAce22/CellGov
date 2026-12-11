# Microtest suite

**PSL1GHT-compiled C microtests run end-to-end as LV2-driven
scenarios from the PPU's own compiled code.** Each one is a small PS3
program that pins one guest-visible behaviour, so CellGov's answer
can be held to a console capture under the reference profile. They live under
`tests/micro/<subsystem>/<name>/`, each with its own `manifest.toml` and
`build.sh`; `tests/micro/README.md` gives the placement rules, and
`cellgov_micro_suite` resolves a test by ID. A family directory, whose
manifest holds a `[family]` table, holds many one-case probes instead:
each row of its `cases.tsv` is a case with the ID `<family>_<row ID>`,
its own ELF under `build/<case ID>/` and its own capture.

An SPU-bearing test drives the full SPU lifecycle through syscalls,
with no harness pre-registration of SPU execution units. Each test's
manifest and sources say what it proves.

## Toolchain

**`tests/micro/support/toolchain/Dockerfile` pins the toolchain that builds
the microtests.** It wraps a named ps3dev nightly release (PPU and SPU
gcc, PSL1GHT, make_self).

**One driver, `tests/micro/support/common/build_microtest.sh`, builds every
microtest.** Its header holds the toolchain requirements, the
`docker build` and `docker run` recipe, and the settings a test can
change: extra PPU and SPU compiler flags, extra libraries and the PRX
import stubs, the SPU program and how the PPU program reaches it, and
a test's own start file. A test's `build.sh` sets its settings and
then runs the driver. A table probe with no `ppu/main.c` builds the
shared case driver `tests/micro/support/common/cases/main.c`. A test whose
build the settings cannot express keeps its own steps.

To build one test, run its `build.sh` in the toolchain image:

```bash
docker build -t ps3dev tests/micro/support/toolchain
docker run --rm -v "$PWD/tests/micro/<subsystem>/<name>:/src" \
    -v "$PWD/tests/micro/support/common:/common" \
    -e COMMON=/common ps3dev bash /src/build.sh
```

Git Bash on Windows needs `MSYS_NO_PATHCONV=1` before `docker run`.

## Observations

**Three runners answer a microtest: CellGov, RPCS3 and a retail
console.** Where the console has answered, its capture is the
reference; the emulator observations are peers.

- **Hardware capture.** A console's answer, committed under
  `tests/micro/<subsystem>/<name>/ps3/<profile>/`, or `ps3/<profile>/<case ID>/`
  in the family directory for a family case. The reference is the capture
  under the reference profile named in
  `tests/micro/console_profiles.toml`; a capture under any other
  profile is a peer.
- **Scenario observations.** RPCS3's interpreter and LLVM answers,
  under `tests/scenario_observations/`. They are settled when both
  decoders agree, and an emulator answer that differs from the
  console's is classified, never copied into CellGov.

A test no runner can run is checked against the values its documented
layout fixes.

CellGov checks each test in two steps:

1. Run it through `observe_with_determinism_check` (two runs must
   produce identical results).
2. Compare the result with its reference in memory: the console
   capture, with the manifest's `[ps3] volatile` bytes blanked on both
   sides, or, for a test with no capture yet, both emulator
   observations via `compare_multi`.
