# Title harness (`cellgov_cli`)

The title harness boots a title from its manifest, and its gate
compares a run against the committed anchor of the cell the run
composed, and against nothing else. Title-specific configuration
lives in TOML manifests under `title_manifests/<content-id>.toml`.
`cellgov_boot::manifest` loads the directory into a registry. The CLI
looks a title up in the registry by:

- short name (`--title <name>`)
- content id (`--content-id <id>`)
- manifest path (`--title-manifest <file>`)

A manifest declares:

- **Source kind.** Where the EBOOT resolves and which key decrypts
  it; see [Source kinds](#source-kinds).
- **Checkpoint kind.** One of:
  - `process-exit`: for a title that calls `sys_process_exit` inside
    the captured window.
  - `first-rsx-write`: for a title whose main loop never exits. The
    first PPU write into the `rsx` reserved region counts as the hit.
  - `pc`: for a specific retired PC.
- **`[rsx]` flags.**
  - `mirror = true` lands the title's GCM put-pointer stores in the
    FIFO cursor instead of tripping `first-rsx-write`.
  - `consume = true` also enables the FIFO consumer (see
    [rsx.md](rsx.md)).
- **`[content]` blobs.** Read-only files registered into
  `Lv2Host::fs_store` at boot by the content provider in
  `apps/cellgov_cli/src/game/content.rs` (see
  [In-memory filesystem](lv2_host.md#in-memory-filesystem)).
- **Checkpoint regions.** The checkpoint manifest names the memory
  regions both runners capture. An EBOOT with more loadable segments
  names more regions (`code`, `data`, `code_hi`, `data_hi`, ...).
- **`system_ver` and `[[bench.matrix]]` cells.** A result is keyed by
  the cell; see [Cells](#cells).

## Source kinds

The source kind decides where the EBOOT resolves and how it is keyed.

- **PSN HDD layout (default).** The EBOOT resolves under the title's
  `game` tree and is NPDRM-keyed. The manifest's `rap_filename` names
  the operator-supplied RAP (decrypt path under
  [EBOOT resolution](#eboot-resolution)).
- **`[source] kind = "disc"`.** The EBOOT resolves under the disc
  tree's `PS3_GAME/USRDIR/` instead, APP-keyed (no RAP).
- **`[source] kind = "firmware-exec"`.** The resolver looks in a
  module directory inside a firmware image. The manifest's `path` is
  relative to the selected firmware entry, and `eboot_candidates`
  names the executable.
  *Why:* the relative `path` is what lets one manifest boot against
  every installed firmware.

A `firmware-exec` title boots as an ordinary guest process with no
install step. It exercises the privileged paths under
[Process privilege](lv2_host.md#process-privilege).

## Cells

A result is keyed by the cell: the title at one firmware version and
one game version.

**The reference cell.** Every title is measured at one firmware, the
reference firmware, 4.93. A title with a PARAM.SFO declares the
reference firmware times its base install with no row. That cell is
the reference: the headline row is measured at it, it is the one cell
the bench sweep requires an anchor for, and nothing in the manifest can
move it.

**`[[bench.matrix]]` rows.** A row declares a further cell beside the
reference, a drift study such as the title at its own floor, or
repeats the reference to attach any of:

- a per-cell cap
- a checkpoint
- a `pending` reason

A row overrides the title-level cap and checkpoint for its own cell
and nothing else. A row is one of two kinds:

- `frontier`: the row expects convergence.
- `probe`: the row exists to observe an incompatibility.

A repeat of the reference is refused if it:

- contains none of a cap, a checkpoint or a `pending` reason
- asks the reference to be a probe

**Firmware-shipped titles.** A firmware-shipped title has no
PARAM.SFO and so no `system_ver`. Its version axis is the firmware's,
its rows are its whole declaration, and each row names a firmware and
no game version. Its reference is its row at the reference firmware,
which it must declare.

## Which firmware a title is measured against

Every title is measured at 4.93, the reference firmware
(`cellgov_boot::manifest::REFERENCE_FIRMWARE`), a constant. No manifest
key points the headline row elsewhere.

Every title also states the firmware it shipped against in its own
`PARAM.SFO`, under `PS3_SYSTEM_VER`, disc and network alike; `02.7600`
names firmware 2.76. That value is the title's floor. It is read,
checked, recorded and warned on, but it names no cell:

- The manifest repeats it as `[title] system_ver`, in the store's key
  spelling. The loader refuses a value that is no system-software
  version, or one newer than the reference firmware.
- An `installed-title-tests` suite checks the repetition against the
  installed table.
- The installer records the same table entry, verbatim, as
  `[title] system_ver` in the install record of every base and update
  it writes. A boot composed under a firmware older than the one
  that entry names warns.
- The title index shows it in its Floor column.

### Rationale now

- **End users run the newest firmware.** A console that plays a disc
  or a network title today runs 4.93. Going below a console's current
  firmware is a service-mode procedure, not a setting, and below 3.55
  it risks a brick, so the combination a floor names is one almost
  nobody can still run.
- **Hardware evidence exists at 4.93 alone.** The PS3 runner's console
  profiles are 4.93 profiles, so a reference cell at 4.93 can be checked
  against a console and one at a floor cannot.
- **One firmware makes titles comparable.** Measured against one
  system-software revision and one sysmodule set, a bug two titles
  share presents as shared.

### Rationale then (superseded)

The previous rule made the floor the reference cell. It read:

> The floor is the frontier map's honest surface. At the floor, the
> title and the firmware were shipped and tested together. A divergence
> there is CellGov's, and the syscall a `No` row names as the next
> implementation target is one the title used on hardware.
>
> Measured on the newest firmware instead, an early title loads a
> sysmodule set and binds a system-software revision nobody who owned
> the disc ever ran. A divergence there may name a syscall that is on
> the boot path only because the title was booted years out of its era.
>
> The cost is real and is stated rather than hidden. Each title is
> measured against the system-software revision and sysmodule set its
> own floor ships, so a bug shared by two titles at two floors will not
> present as shared.

That argument still holds for the floor cell, which a manifest may
declare as a drift study; it no longer names the headline.

### Shipped firmware on a disc

A disc ships the PUP its floor names in `PS3_UPDATE/PS3UPDAT.PUP`. The
disc install:

- registers it as an ordinary `firmware/<version>` entry. The PUP is
  validated and its version read in place; it is unpacked only when
  the store records no entry under that version.
- writes the version on the title record as `[title] shipped_firmware`.

A boot of that title with no `--fw` selects it. One dump of one disc
is then a closed fixture that contains:

- the executable
- the data
- the system software it was certified against

A network title states the same floor and ships nothing to satisfy it.

### Where results render

The [title matrix](../reference/titles/README.md) tracks per-title status, one row per game
title at its reference cell. The status is:

- boot checkpoint reached
- cross-runner observation match

A Config column names the reference cell, and a Floor column the
title's floor. Every declared cell of one
title, measured or not, is on that title's own page under
`docs/reference/titles/<content-id>.md`: a grid with firmware down the side and
game version across.

The system software has its own page,
[the firmware page](../reference/firmware.md). The page has one row per firmware
version the system software's manifest declares, with the same
verdict columns. Its 4.93 row is the reference, as it is for every
title; the other rows are drift studies.

*Why:* the system software ships inside every firmware image, states
no floor of its own, and its version axis is the firmware axis. A
`Year` or a `Config` column beside the games would mean something
different from every other row.

Splitting the presentations is what keeps each readable:

- One table cannot express the product of every version and stay the
  page people screenshot.
- Folding a title's other cells into the headline row would state
  several measurements as one.

The grid distinguishes a declared cell with nothing recorded from an
intersection the manifest never declared.

*Why:* rendering a hole and a boundary the same makes a coverage table
lie about its own gaps.

### Generated page set

`titles-gen` owns the whole set it writes:

- the title index
- the firmware page
- one page per title in the registry

A page under `docs/reference/titles/` that no title claims is removed on the
next run, and named as it goes.

*Why:* a title dropped from the registry cannot leave a page behind
that still appears current.

The drift gate compares the set rather than each file, and fails on
the orphan.

Each committed file is checked against the cell it sits in. A summary
is refused if it:

- states a firmware or a title version other than the one its
  directory names
- is filed under a cell the manifest does not declare
- is at a path no cell key names at all

*Why:* the path is a claim about what a file is, and an unchecked
claim is how a curated matrix stops being curated.

## Title anchors and witnesses

An anchor is evidence about a cell, so it is filed under one:

```
tests/fixtures/<content-id>/cellgov/anchors/fw-<ver>/<game-ver>/
  boot_summary.json
  boot_history.jsonl
```

A firmware-shipped title has no game-version axis, so its anchors sit
one level shallower. The path names every axis the cell has and no
segment standing for one it does not.

Nothing keys an anchor by content id alone.

*Why:* the moment two firmwares can coexist, a witness moved by a
firmware swap and a regression are indistinguishable.

The cross-runner triple is filed the same way, under
`tests/fixtures/<content-id>/cross_runner/fw-<ver>/<game-ver>/`. The
two schemes share one tail and one notion of which cell an artifact
belongs to. A committed file states the firmware it was measured
against. A file whose statement disagrees with the cell it sits in is
refused.

*Why:* the directory alone is a claim nothing checks.

### Gated cells

A gated cell normally has a committed anchor. The gated cells are the
reference cells, one per title:

- a game title's reference firmware times its base install
- the system software's reference firmware row

When something outside the registry stops a gated cell being
measured, a `[[bench.matrix]]` row for that cell states the reason.
Such causes include:

- a firmware that cannot be obtained
- a defect that ends the boot before the checkpoint

The gate holds the reason rather than tolerating a silent hole. A cell
that states a reason and has an anchor anyway is refused too.

*Why:* the reason cannot outlive what it described.

A title's other cells are drift studies and are not gated: declaring
one stays free. `boot bench --all` reports one with no anchor as not
gated and fails on it never; one with an anchor is still compared
against it.

### Witnesses

Each cell's expected boot behaviour is committed data, not test code.
`boot_summary.json` records:

- the step count
- the outcome
- the per-step budget
- the identity triple the measurement was taken against
- a witness set: named counters the boot emits as `BENCH_*` stderr
  lines (atomic-op executions, invariant breaks, PRX load misses, ...)

Every witness has a class:

- `exact`: any movement is a finding;
- `at-least`: a floor; losing coverage is a regression;
- `absent`: the boot does not reach this path;
- `informational`.

The checker also verifies that each recorded witness's emitting line
appeared in the boot output.

*Why:* deleting an emitter cannot leave an `absent`-class witness
vacuously green.

The parser rejects unknown keys and duplicate lines rather than
guessing.

Every `BENCH_*` line the boot path emits is either tracked in that
line table or listed as diagnostic-only, with the reason it has no
witness:

- a run-dependent key set
- a line repeated per module
- a line suppressed on the quiet path

A test checks the emitters against that split.

### Recording anchors

`dev record-anchors` is the only writer. It records the cells the
registry declares:

- the reference cell every title with a floor declares
- every `[[bench.matrix]]` row

It refuses a cell the registry does not declare.

*Why:* the store may hold ten firmwares, and a declared cell is the
reference or one somebody reviewed into a row.

`--fw` and `--game-ver` narrow the recording to the declared cells
they name.

Each recording:

1. re-measures the cell at its own cap and checkpoint
2. rewrites the anchor (outcome included)
3. appends one line per real move to that cell's append-only
   `boot_history.jsonl`

Blessing a change is therefore a reviewable data diff. Per-cell files
start empty rather than inheriting anything.

*Why:* a reader that has to treat absence as "some earlier firmware"
cannot say what it is looking at.

An anchor also constrains the store it was measured against. Removing
a firmware version a committed anchor names is refused unless
overridden.

*Why:* the cells naming that version would otherwise fail their next
measurement on an unresolved firmware rather than on a missing one.

The gate reads the registry and the anchor tree from the same root, so
it returns the same result wherever the process was started.

*Why:* resolving one of them against the working directory would make
it a refusal that only fires from inside the checkout.

### The anchor gate

The gate compares a run against the anchor of the cell the run
composed, and against nothing else. Three cases are handled
specially:

- **A cell with no committed anchor** reports `NOT RECORDED` and gates
  nothing, the same way a retargeted run reports `NOT COMPARED`.
- **A retargeted run** is a run under a boot override
  (`--skip-module-start`, `--force-system-authid`, `--prx-base`,
  `--disable-module-start-hle-stubs`). It composes the same cell as a
  clean run, but its run identity names the override set. The gate
  reports it incomparable, and `dev record-anchors` refuses to file it.
- **A run that composed no cell at all** -- an unmanaged
  `--firmware-dir` tree, or a title the store does not hold -- has no
  key to file evidence under. It is reported incomparable rather than
  compared against a neighbouring cell.

The gate also compares the identity the anchor embeds against the one
the run composed. The identity mismatch then exposes an anchor file,
instead of letting it substitute for this cell's measurement, when it
was:

- hand-edited
- copied in from another cell
- measured before one half of the identity triple was installed

`boot bench --all` runs that gate over every declared cell of every
registry title. It runs one cell after another in registry order, and
prints one summary line per cell and a tally. The cell list is the
registry's, the same list `dev record-anchors --all` records. A
declared cell that was never recorded is therefore a finding
(`not recorded`, exit 1).

A cell is reported by name and gates nothing if:

- this machine does not hold its firmware or dump
- a `[[bench.matrix]]` row declares it pending

A sweep that holds no cell at all exits 1.

The sweep's status is its worst cell's, in the single run set's order:

1. a determinism break
2. a moved anchor
3. a failed boot

The cells run serially.

*Why:* serial cells make the report the same every time, and no two
boots contend for host memory.

Each cell is composed by the firmware and game version its row names,
and the composed key is checked against the declared one before
anything is measured.

```mermaid
flowchart LR
  all["boot bench --all"] -->|one declared cell at a time| bb
  bb["boot bench --title NAME --fw F --game-ver V"] --> boot["N subprocess-isolated boots (--runs, default 3)"]
  boot --> lines["BENCH_* stderr lines"]
  lines --> chk["witness checker: exact / at-least / absent / informational; every recorded emitter must appear"]
  base["anchors/fw-F/V/boot_summary.json"] --> chk
  chk -->|all hold| ok["anchor matches"]
  chk -->|any moved| fail["fails, naming every moved witness"]
  fail -.->|a movement you can name| ra["record-anchors --title NAME"]
  ra --> base
  ra --> hist["one line appended to that cell's boot_history.jsonl"]
```

### What a run set gates on, and what it only reports

A run set separates two questions the same invocation answers.

**Determinism is a hard gate.** Every run of the set is compared
against run 1 on four surfaces:

- retired steps
- boot outcome
- the budget the run resolved
- the whole witness map parsed out of the `BENCH_*` stderr lines

*Why:* the witness map is what catches a counter that moves while the
step count holds. The budget is a per-run result because each child
re-resolves its own composition.

A disagreement exits nonzero and localizes the break. It re-runs the
boot twice more under `--save-state-trace` and feeds the two traces
to the same comparison `diff diverge` uses. The report then names the
first divergent step, PC and hash.

Those re-runs take `DeterminismCheck` mode, which the measured runs
do not. A break that mode fails to reproduce therefore reports as
identical, and the line says which.

Above a step cap, the localization runs no boot itself. The report
names the two `bench-once` commands and the `diff diverge` that
follows them.

*Why:* the mode records a state hash per retired instruction.

The cap is checked against the longest run of the set.

*Why:* a moved step count is one of the breaks that triggers the
localization.

A set of one run reproduces nothing, and says so where the gate
verdict would go.

**Throughput only reports.** The set estimates cost as min-of-N.

*Why:* contention only ever adds time, so the fastest run is the
least contaminated.

The set reports the cross-run spread against a noise ceiling. Above
the ceiling, it says `INCONCLUSIVE` and exits 0.

*Why:* elapsed time on a host running anything else measures the
host. Gating on it inverts the polarity -- the busier the machine, the
likelier the gate trips on a run that regressed nothing.

`--strict-perf` turns "no throughput verdict" into a nonzero exit, for
a box with nothing else on it. It needs two runs to have a spread to
enforce, and refuses a one-run set.

### Title suites

The title suites (`title_witnesses`, `authority_id`) sit behind the
`installed-title-tests` cargo feature, because they need the
operator's owned dumps. Within a run, boots split "not installed" from
"boot failure" via explicit stderr markers
(`BENCH_TITLE_NOT_INSTALLED`, `BENCH_BOOT_INPUTS_RESOLVED`). The
boots skip missing titles by name, and fail unless at least one title
booted.

An external-data-gated suite locates its fixtures the way the boot
path does: through the install record that identifies the tree, never
through a layout path of its own. "Not installed" is then the absence
of a record. A record identifying a tree whose file is gone fails as
drift rather than passing over.

*Why:* every suite then reads one layout, and each moves with the
artifact when an installer's target changes.

### Adding a title

Adding a title is a single-file TOML commit under `title_manifests/`.
No Rust change is needed while the title fits the existing checkpoint
kinds (`process-exit`, `first-rsx-write`, `pc`) and the standard PS3
VFS layout.

`--checkpoint <kind>` overrides the manifest default per run for
targeted diagnostics, e.g. `--checkpoint pc=0xADDR` for
step-count-aligned A/B measurements.

### Child flags under `boot bench`

`boot bench` forwards the selection flags to each child, not the paths
they resolved to.

*Why:* `boot bench` measures a set of subprocess boots. Handing a
child a resolved directory would make it read an unmanaged tree and
compose no store mounts, and the set would measure different guest
trees.

`boot bench` refuses by name the flags that describe a single child:

- the trace and load-profile paths it writes
- the index it reports

*Why:* the two commands share one argument struct, so those flags
parse on both and mean something on only one. One path cannot serve
several measurements, and the set stamps each child's index itself.

## Version selection

A boot identifies which firmware and which title version it runs.

*Why:* the store keys firmware on its version and a title on its base
plus each installed update.

`--fw <version>` and `--game-ver base|<version>` resolve against the
install records, and the same contract governs both:

- A flag names a version that must exist.
- No flag, with exactly one candidate, selects that candidate.
- No flag, with zero or several candidates, refuses and lists what is
  installed.

There is no `latest`. Version strings are compared verbatim rather
than normalized.

*Why:* a lexical winner would decide silently which of two versions a
measurement was taken against.

### Disc titles and the shipped firmware

A disc title has its firmware candidate before the count is taken.
Its record names the version the disc shipped. With no `--fw`, that
version is selected whatever else the store holds, and the banner says
so (`firmware 3.55  (shipped with this disc; ...)`).

A recorded version that is no longer installed is refused by name. The
refusal gives the disc reinstall and the firmware install as the ways
back. The version is not replaced by whichever firmware happens to be
the only one left.

These take the count instead:

- a disc whose record names no version because it carries no update
  package
- a disc whose record names no version because it was installed with
  `--no-firmware`
- a disc whose record names no version because it was installed
  before the record carried the `shipped_firmware` field
- every network title

Nothing prompts. The refusal that lists what is installed and names
`--fw` is the question.

*Why:* the boot commands run headless, under `boot bench`, and in CI.

`--game-ver` is refused for a `firmware-exec` title.

*Why:* its executable ships inside the firmware, so its version axis
is the firmware axis and `--fw` is what selects it.

### Guest tree composition

The selection composes the guest tree from the records, not from a
path convention:

- `/dev_flash` comes from the firmware entry.
- A disc title keeps its `/dev_bdvd` mount whatever is selected.
- `/dev_hdd0/game/<id>` is served by one of:
  - the base alone
  - a selected update alone, for a disc title
  - a selected update ordered ahead of the base, for an HDD title,
    which is how a patch package lands on hardware

The composed license directory is the content union of the live one
and each title's own. It refuses by name when two same-named files
differ.

Nothing is copied or merged. An update is a second mount root (ordered
roots in [lv2_host.md](lv2_host.md#in-memory-filesystem)), so the
bytes under test are the bytes that were installed.

The composition identifies itself by an identity triple, and each
half is checked against the tree it names:

- **Firmware half.** It comes from the entry's record and the
  `firmware.toml` inside its tree. The two must agree on version and
  source digest.
- **Game half.** It comes from the record of the tree that leads the
  executable probe (the selected update's, else the base's) and from
  that tree's own `PARAM.SFO`. The version is published under the key
  the table named it by: `APP_VER`, or `VERSION` for a table that has
  no `APP_VER`. The same string under the two keys is two different
  identity triples.

The composition is refused by name if the table:

- disagrees with its record
- is missing
- does not parse

*Why:* the run must not claim a version its tree does not contain.

`--firmware-dir` is an expert escape hatch that names a tree outside
the store. It:

- is mutually exclusive with `--fw`
- composes no `/dev_flash` mount
- marks the run as having no firmware version, which makes it
  incomparable against a committed anchor

Every boot-family command prints the resolved selection on stderr
before any other output.

## EBOOT resolution

EBOOT resolution probes the composed directories in order, and the
first hit wins. Within each directory, it tries the manifest's
`eboot_candidates`. A selected update is probed before the base it
patches, so the patch's executable is the one that runs.

The canonical candidate order puts `EBOOT.BIN` first. The encrypted
SCE source is therefore the source of truth, and a stale
operator-decrypted `EBOOT.elf` cannot shadow it.

A title the store does not hold derives its one directory from
`<vfs-root>` instead.

CellGov decrypts the encrypted `EBOOT.BIN` in memory at boot through
`cellgov_install::sce::decrypt_self_to_elf`:

- **Disc titles:** APP-keyed.
- **PSN-HDD titles:** RAP-keyed NPDRM. The RAP file named by the
  manifest's `rap_filename` is read from
  `<vfs-root>/home/00000001/exdata/`.

`<vfs-root>` defaults to `vfs/dev_hdd0`, the CellGov-owned VFS that
`cellgov title install` populates from a user's PKG or disc-image
dumps. `--vfs-root` or `$CELLGOV_PS3_VFS_ROOT` overrides it, and also
decides which store the selection reads. `tools/rpcs3/` holds an RPCS3
checkout for offline baselines only.

```mermaid
flowchart TD
  sel["--title / --content-id / --title-manifest"] --> reg["registry from title_manifests/*.toml"]
  reg --> ver["--fw / --game-ver against the install records"]
  ver --> kind{"source kind"}
  kind -->|"PSN HDD (default)"| hdd["game tree USRDIR/, update ahead of base"]
  kind -->|disc| bd["update USRDIR/, then disc PS3_GAME/USRDIR/"]
  kind -->|firmware-exec| vsh["manifest path/ under the selected firmware entry"]
  hdd --> sce{"SCE-wrapped?"}
  bd --> sce
  vsh --> sce
  sce -->|"NPDRM: rap_filename from home/00000001/exdata/"| rap["RAP-keyed decrypt"] --> elf
  sce -->|APP-keyed| app["APP-key decrypt"] --> elf["plaintext ELF in memory"]
  sce -->|raw ELF| elf
```

### Diagnostic commands

The diagnostic surface is:

- `boot run --title <name>`: fault-driven bring-up run with full
  per-step coverage (insn tally, PC hit counts, syscall summary).
- `boot bench --title <name>`: `--runs` subprocess-isolated boot
  runs per invocation (default 3). The split sidesteps wall-time
  drift from guest-memory allocation / page-commit reuse across
  `Runtime` instances in one process. `--checkpoint pc=0xADDR`
  stops at a specific retired PC for A/B measurements that need
  identical step counts across runs.
- `dev prx-imports <path>`: decodes any raw `.prx` or SCE-wrapped
  `.sprx` (SCE wrappers auto-detected and decrypted via
  `cellgov_install::sce`) and prints the module's internal name,
  export namespaces, and full import table.

### Output streams and progress

Every boot command splits its two streams by audience:

- stdout contains the run's result and the guest's own output.
- stderr contains the selection banner, the witness lines the anchor
  check reads, and the progress bar.

The banner is followed by one warning line per composed entry (the
base, and the selected update) whose recorded `PS3_SYSTEM_VER` names a
newer firmware than the one selected. The line is a warning and never
a refusal.

*Why:* booting a title under its floor is a supported experiment, and
the line is what tells a fault on a missing module or NID apart from a
fidelity regression.

The split is what lets a parent spawn a boot and parse both streams.
The pair reads its child's result line off stdout and the same child's
witnesses off stderr. A parent that captures either stream passes
`--no-progress`, so a bar cannot render into a pipe.

Progress reports against `cellgov_terminal`'s sink. It counts the
steps the loop itself retires -- the count the run prints and the
anchor records.

The finish line is the step count the cell's committed anchor
recorded. The ratio and the ETA therefore predict the anchor, and a
run that passes it is shown as past it. Two cases differ:

- A cell with no anchor, or a run an override retargets, counts steps
  and predicts nothing.
- A cap below the anchor is where the run ends, so the bar counts down
  to the cap instead.

A command that writes lines while it works declares that when it
starts the bar. The renderer then reports at thresholds instead of
redrawing a frame in place.
