# Facts

The facts that CellGov reads from the firmware and from the hardware
documents, one fact to a row, each with its citation. A code comment
holds only the facts that its item implements. The chain of reads
behind a value is kept here, one stated fact at a time. A recompiler
author or hypervisor work checks a claim here; a reader of the code
follows the `Facts:` line of the item.

The facts are text tables, in the form of the LV1 and LV2 archives
under `../lv1/` and `../lv2/`. `cellgov_archive` holds the table
format, and `cellgov_facts_archive` holds the row rules and renders
`sql/schema.sql` and `sql/build.sql`. The test
`committed_tables_keep_the_row_rules` fails when a table breaks a rule below, and
`committed_archive_matches_generator` fails when a rendered file is stale. Regenerate the
rendered files with:

```text
CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator
```

## Query the facts

Run `cellgov dev ref facts` from the workspace root. The first query
builds the shared database. Later queries rebuild it when a source changes.
Add `--all` to include withdrawn facts.

```text
cellgov dev ref facts list --tag unit:ppu --image lv1 --fw 4.93
cellgov dev ref facts show hw.ppu.kernel_partition.1
cellgov dev ref facts find 0x2c47ac-0x2c47bc
```

## Add and change the facts

Change the tables with these commands, from the workspace root. An edit
by hand is allowed, and `check` then names a broken rule and its row.

| Command | Does |
| --- | --- |
| `cellgov dev ref facts add <id>` | Adds a fact with its citations and tags. |
| `cellgov dev ref facts edit <id>` | Changes the text, the columns, the citations or the tags of a fact. |
| `cellgov dev ref facts withdraw <id> --replaced-by <id>` | Marks a wrong fact `withdrawn`, and points earlier withdrawn rows to the live fact. |
| `cellgov dev ref facts tag add <tag>` | Adds a tag to `tag.tsv`. |
| `cellgov dev ref facts check` | Checks every row rule. |

```text
cellgov dev ref facts add lv1.area.call.check_order --text-file text.txt \
    --evidence disasm --fw 4.93 --image lv1 --address 0x2ea35c \
    --cite-file sources.txt --tag image:lv1
cellgov dev ref facts edit lv1.area.call.check_order --text-file text.txt
cellgov dev ref facts withdraw lv1.area.call.check_order \
    --replaced-by lv1.area.call.check_order_2
```

A command applies the change, checks the result against the same rules
as `committed_tables_keep_the_row_rules`, and only then writes. A
refused change writes no file, and the error names the rule and the
row. A line number in the error counts the rows of the changed table.
Each new row goes to the place of its key, and every other row keeps
its bytes. The commands do not resolve citation tags; the citation
guard does.

A fact with a citation is `current`, and `add --stated` records a fact
that has none. `edit --cite` makes a `stated` fact `current`. In `edit`,
the value `none` clears a column.

Fact text holds backticks, quotes and spaces. `--text-file`,
`--cite-file` and `--description-file` take it from a file, or from
standard input with `-`, so no shell changes it. `add --help` shows the
form for Git Bash and for PowerShell.

## The tables

| Table | Key | Holds |
| --- | --- | --- |
| `tables/fact.tsv` | `id` | One row for each fact. |
| `tables/fact_citation.tsv` | `fact_id`, `citation` | Each source of a fact, one row each. |
| `tables/fact_tag.tsv` | `fact_id`, `tag` | Each tag of a fact, one row each. |
| `tables/tag.tsv` | `tag` | Each tag and what it stands for. |

Each table has a header row, and its rows sort by the key, byte by
byte. A cell is never empty; `none` stands for no value. Git keeps the
tables with the `union` merge, so two branches that add rows both keep
them, and the sort test then names any row out of place.

The columns of `fact.tsv`:

- `id`: the fact's id.
- `fw`: the firmware version that the fact was read on, a row of
  `../lv2/tables/firmware.tsv`, or `none` when no single version applies.
- `image`: the image that the fact was read from, as a firmware tag
  names it, such as `lv1` or `sys/external/liblv2.sprx`, or `none`.
- `address`: where in the image the fact lies: `0x` and lowercase hex
  digits with no leading zero, a range `<lo>-<hi>` of two of them, or
  `none`. An address requires both an image and a firmware version.
  A fact can name an image without a version when it describes that
  image across versions and leaves the address unset.
- `evidence`: the kind of source that the fact rests on, one of
  `disasm`, `capture`, `census`, `outside`, `image_search` and `document`:
  - `disasm`: a read of a firmware image with `cellgov dev disasm`;
  - `capture`: a capture of the reference console;
  - `census`: a constant of a census table, such as
    `DEVICE_REGISTER_READS`;
  - `outside`: a source outside the repository, named by its file and
    function;
  - `image_search`: a search of a whole image;
  - `document`: a page of a manual or a paper.
- `status`: one of `current`, `stated` and `withdrawn`:
  - `current`: the fact holds, and one or more citation rows give its
    source;
  - `stated`: the fact has no source yet, and has no citation row;
  - `withdrawn`: a read showed the fact wrong.
- `replaced_by`: for a `withdrawn` fact, the id of its live replacement.
  If that replacement is withdrawn later, update the earlier rows to
  point directly to the live fact. The value is `none` for every
  non-withdrawn fact.
- `text`: the fact, one sentence in the present tense.

## The rules for a row

- **One fact.** One sentence in the present tense. It states what one
  read shows. It does not argue from an earlier row: "so ..." and "by
  construction" do not appear in a row.
- **Its citation.** Each source of the fact is one row of
  `fact_citation.tsv`. A firmware, document or web tag is copied
  whole, as the code comment held it. A tag is never reworded or
  dropped. The citation guard checks each tag in this table as it
  checks one in code. A source with no tag form goes in the cell as the
  code names it:
  - a console capture: its constant in a code span, such as
    `NET_CONTROL_CAPTURE`;
  - a census table: its constant in a code span, such as
    `AUDIO_PATH`;
  - an outside source: its file and function, such as a Linux driver
    file;
  - a search of a whole image: "a search of the image for ..." and
    what the search looked for.
- **Names as the code names them.** A constant, a type or a function
  is named in a code span with its name in the code, such as
  `STATUS_INDICATOR_BUS_MAX`. A row gives no value that the constant
  holds; the constant holds it.
- **A conclusion stays on its item.** When an item depends on a
  conclusion, such as "an opened network device has the state word 2",
  the item's doc comment states it, and its `Facts:` line names the
  rows that support it.
- **A row is never deleted.** A fact read on another firmware version
  is a new row with its own `fw`. A fact found wrong becomes
  `withdrawn`, with `replaced_by`; its row and its citations stay.

## Ids and tags

A fact id is a slug that the author writes: two or more words of
lowercase letters, digits and `_`, joined by `.`, such as
`lv1.network.net_control.check_order`. The first word names the area,
such as `lv1` or `hw`.

A tag is `<kind>:<name>`. The name is lowercase letters, digits and
`_ . / -`. The kinds are `image`, `hcall`, `syscall`, `unit` and `topic`:

- `image`: a firmware image, such as `image:lv1`;
- `hcall`: a hypercall, by its name in `../lv1/tables/hypercall.tsv`,
  such as `hcall:net_control`;
- `syscall`: an LV2 syscall, by its number in
  `../lv2/tables/presence.tsv`, such as `syscall:368`;
- `unit`: a hardware unit, such as `unit:ppu`;
- `topic`: any other subject, such as `topic:time_base`.

`tag.tsv` lists each tag once, and `fact_tag.tsv` gives a fact its
tags. A test fails on an `hcall:` or `syscall:` tag that names no row of
its archive. An `image` tag in `fact_tag.tsv` must match the fact's
`image` column. Write tag references in fact text and tag descriptions
in single-backtick code spans. The loader checks those references
against `tag.tsv`.

## The `Facts:` line

The doc comment of a module or an item whose facts are here ends with
one line that names their tags or fact ids, each in a code span:

```rust
//! Facts: `hcall:net_control`.
```

The form is `Facts: <tag or fact id>[, <tag or fact id>...].`.
For a long list, wrap after a comma and end the list with one period.
The guard checks the full list, including a continuation that begins
with a code span after an early period, and rejects the early period.
The guard scans Rust files under `apps/`, `bridges/` and `crates/`, except
the `*_guard.rs` files, which hold examples of the text that they reject.
It also scans the workspace README, public Markdown under `docs/`,
and READMEs under `apps/`, `bridges/`, `crates/` and `tests/micro/`.
It checks tag references in single-backtick code spans in Rust comments
and Markdown prose. It checks explicit lists in plain-text fences and
in unlabelled fences in Markdown files that begin with a list.
It checks lists in Rust comments, including those in fenced Rust
examples that tokenize. This includes Rust examples in Rustdoc.
Use a `Facts:` line to refer to a fact by id. A withdrawn id fails the
guard, which reports its replacement.

## What goes in a row and what goes in an archive table

The LV1 and LV2 archives are tables with fixed columns, and a drift
test or a census command writes most of them. A fact goes into an
archive table only when the table already has its column, such as the
answer of a hypercall number or the fidelity of a syscall slot. Every
other reverse-engineered fact is a row here: the order of a handler's
checks, the offsets that it reads, the inputs of a kernel call, and the
reads behind a value.

## The converted facts

The facts that predate the tables were markdown pages, one page to a
hypercall group or a hardware unit, and are now rows. Their ids have
the form `<area>.<page>.<section>.<n>`, and their tags follow the page
and the section:

- a hardware page is the tag `unit:<page>`, such as `unit:ppu_storage`;
- an lv1 page is the tag `topic:lv1.<page>`, such as `topic:lv1.uart`;
- a section of one hypercall is the tag `hcall:<name>`;
- any other section is the tag `topic:<area>.<page>.<section>`, with
  the section's heading as its description.

## Building a database

The text tables are the archive. Build a database from them, in this
directory, with the sqlite3 shell 3.53.0 or later:

```text
sqlite3 facts.db < sql/build.sql
```

`build.sql` reads the firmware table from `../lv2/` as
well, so each `fw` resolves inside the database. The database is
gitignored. The schema sets `user_version` to 1.

## Files

| File | Owner | Regenerate | Gate |
| --- | --- | --- | --- |
| `README.md` | generated | `CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator` | `committed_archive_matches_generator` |
| `sql/build.sql` | generated | `CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator` | `committed_archive_matches_generator` |
| `sql/schema.sql` | generated | `CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator` | `committed_archive_matches_generator` |
| `tables/fact.tsv` | curated | `cellgov dev ref facts add`, `edit`, `withdraw`, `tag add` | `committed_tables_keep_the_row_rules` |
| `tables/fact_citation.tsv` | curated | `cellgov dev ref facts add`, `edit`, `withdraw`, `tag add` | `committed_tables_keep_the_row_rules` |
| `tables/fact_tag.tsv` | curated | `cellgov dev ref facts add`, `edit`, `withdraw`, `tag add` | `committed_tables_keep_the_row_rules` |
| `tables/tag.tsv` | curated | `cellgov dev ref facts add`, `edit`, `withdraw`, `tag add` | `committed_tables_keep_the_row_rules` |

| Owner | Meaning |
| --- | --- |
| extracted | Written only by the census emitter from firmware bytes, under anchor discipline. |
| generated | Rendered from code; a drift gate fails when the committed copy is stale, and under CELLGOV_REGENERATE=1 writes it. |
| curated | CellGov's own claims, loader-validated, with provenance on every row. |
| attributed | Community or non-public facts, with a source on every row, never merged into extracted rows. |
