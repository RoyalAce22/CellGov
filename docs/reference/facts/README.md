# Fact pages

The facts that CellGov reads from the firmware and the hardware
documents, one fact to a row, each with its citation. A code comment
holds only the facts that its item implements. The chain of reads
behind a value is kept here, one stated fact at a time. A recompiler
author or hypervisor work checks a claim here; a reader of the code
follows the link from the item.

## Indexes

| Directory | Holds | Index |
| --- | --- | --- |
| `lv1/` | The lv1 hypercalls: one page for each hypercall group of `cellgov_lv1`, shared by the group's ABI facts in `cellgov_ps3_abi`. | [lv1/README.md](lv1/README.md) |
| `hw/` | The hardware units and the models that CellGov builds of them: one page for each unit. | [hw/README.md](hw/README.md) |

Each directory has its own index, and only its own pages are listed
there. A new page goes into the index of its directory.

## The form of a page

- The page opens with one paragraph: what the page covers, and the
  image or document its facts come from.
- Each section covers one hypercall, one handler path or one hardware
  structure. The section heading names it as the code does, such as
  `` `net_control` ``.
- Each section holds one table with two columns, `Fact` and
  `Citation`. A row holds one fact.

| Fact | Citation |
| --- | --- |
| The `net_control` handler starts at this address. | [OFW-4.93 lv1 a:0x307D2C] |

The rules for a row:

- **One fact.** One sentence in the present tense. It states what one
  read shows. It does not argue from an earlier row: "so ..." and "by
  construction" do not appear on a page.
- **Its citation.** The `Citation` cell holds the tag of each read that
  the fact rests on, as the code comment held it. A tag is never
  reworded or dropped. The citation guard checks the tags on these
  pages as it checks them in code. A source with no tag form goes in
  the cell as the code names it:
  - a console capture: its constant in a code span, such as
    `NET_CONTROL_CAPTURE`;
  - an outside source: its file and function, such as a Linux driver
    file;
  - a fact that rests on a search of a whole image: "a search of the
    image for ..." and what the search looked for.
- **Names as the code names them.** A constant, a type or a function
  is named in a code span with its name in the code, such as
  `STATUS_INDICATOR_BUS_MAX`. The page gives no value that the constant
  holds; the constant holds it.
- **A conclusion stays on its item.** When an item depends on a
  conclusion, such as "an opened network device has the state word 2",
  the item's doc comment states it, with a link to the page section
  whose rows support it.

## What goes on a page and what goes in an archive table

The LV1 and LV2 archives under `../lv1/` and `../lv2/` are tables with
fixed columns, and a drift test or a census command writes most of
them. A fact goes into an archive table only when the table already
has its column, such as the answer of a hypercall number or the
fidelity of a syscall slot. Every other reverse-engineered fact goes on
a fact page: the order of a handler's checks, the offsets that it reads,
the inputs of a kernel call, and the reads behind a value. A table
gets no new prose column, because its columns belong to the code that
writes it.

## The link from the code

The doc comment of a module or an item that a page explains ends with
one line that names the page and the section, or the sections when the
item rests on more than one:

```rust
//! Facts: `docs/reference/facts/lv1/network.md`, section `net_control`.
```

The path is a code span, so rustdoc does not resolve it, and a search
for the page name finds every item that points at it.
