# Microtests

Each microtest is a small PS3 program with a manifest. CellGov runs it,
and the reference console runs it through `runner_ps3`; the committed
console capture is the answer CellGov is checked against.

## Layout

```
tests/micro/
  README.md
  console_profiles.toml  ps3_gaps.tsv  console_crashes.md  console_crashes.tsv
  lv1_peek_spaces.tsv  lv1_ram_bound.tsv
  support/common/       the build driver, start file, shared headers and scripts
  support/toolchain/    the Dockerfile of the pinned ps3dev image
  ppu/  spu/  lv1/  lv2/  rsx/  spurs/  loader/
    <ID>/               one test
```

## Rules

- **The ID is the leaf name.** A test lives at
  `tests/micro/<subsystem>/<ID>/`. The ID keeps its prefix
  (`ppu/ppu_issue_layout/`), and it does not change when the test moves:
  capture provenance records it, so a new ID needs a new console capture.
- **One level of grouping.** A subsystem directory holds only test
  directories: a microtest, which holds a `manifest.toml`, or a peek
  capture, which holds a `peek/` directory and no manifest. The resolver
  (`cellgov_micro_suite`) refuses a test directly in `tests/micro/`, a
  test below a directory of a subsystem directory, two tests with one
  ID, and a directory that holds `ps3/` captures but no `manifest.toml`.
- **Placement.** A test goes in the directory of its name prefix:
  `ppu_`, `spu_`, `lv1_`, `lv2_`, `rsx_` or `spurs_`. A test with no
  prefix goes in the directory of what it asserts: `loader/` for the ELF
  loader, `spu/` for an SPU behavior, `lv2/` for a kernel call.
- **Shared files.** Every build reads `support/common/`; no test copies
  a helper, a start file or a system call number from it. The suite
  files stay at the top.
- **Rust finds tests by ID.** Code and tests reach a test directory, its
  build output and its captures through `cellgov_micro_suite`, never
  through a written path.

## Building one test

Mount the test directory at `/src` and `support/common/` at `/common`:

```
docker build -t ps3dev tests/micro/support/toolchain
MSYS_NO_PATHCONV=1 docker run --rm \
    -v "$PWD/tests/micro/<subsystem>/<ID>:/src" \
    -v "$PWD/tests/micro/support/common:/common" \
    -e COMMON=/common ps3dev bash /src/build.sh
```

`bash .github/ci.sh micro-build` builds every test this way.
