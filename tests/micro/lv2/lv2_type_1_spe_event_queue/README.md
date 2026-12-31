# lv2_type_1_spe_event_queue

A read-only capture of the event queue of the 4.93 kernel's type 1 SPE on
the reference console. The kernel loads each encrypted program segment
through this SPE. The queue was empty while the console was at the XMB.

`cellgov_lv1` holds its own answer to the capture in
`segment_event_queue_capture_tests`.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the words the read returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware and webMAN MOD.
- On 2026-12-29, `cellgov ps3 peek --space lv2 --width 8` read the
  doublewords below through webMAN's `peek.lv2` command, after the console
  had booted to the XMB. It read each page twice, and the two reads agree.
  It wrote nothing to lv1 or lv2.
- The offline sources do not settle the question. The kernel's code shows
  which events it takes, and not which events the SPE program gives.
- No console-identifying value is in this directory.

## Where the queue is

The object of the type 1 SPE is at 0x80000000003ddf48; see
`lv2_logical_spe_object`. All four words are in the kernel's data segment,
at addresses that the image gives. No address comes from a word that the
console returned.

- The constructor makes the queue at +128 of the object
  [OFW-4.93 lv2_kernel a:0x800000000004f108-0x800000000004f11c], and the
  create function links the event port at +96 to it
  [OFW-4.93 lv2_kernel a:0x800000000004f27c-0x800000000004f290].
- A queue holds the address of its first event at +72 and of its last
  event at +80. A new event goes behind the last one
  [OFW-4.93 lv2_kernel a:0x800000000002b464-0x800000000002b484]. A wait
  takes the first one off
  [OFW-4.93 lv2_kernel a:0x800000000002b488-0x800000000002b4c8].

## What the capture shows

The kernel empties the queue only before hypercall 99
[OFW-4.93 lv2_kernel a:0x800000000004eebc-0x800000000004eec8]. After the
call and after each block it waits for one event. So an event that the
kernel does not wait for stays in the queue until the next request.

The first and the last event are both 0, so the last request before the
read left no such event. lv1 gives an event for the end of a program. If
the last request loaded a segment, a mailbox word for the last block as
well as that event would be one event too many, and one of the two would
still be in the queue.

The capture does not tell which request was the last one. The kernel also
makes requests with no command queue, and so with no blocks, through this
SPE [OFW-4.93 lv2_kernel a:0x80000000000596bc-0x8000000000059714]. Such a
request empties the queue first. So the capture agrees with a program that
writes no mailbox word after the last block, and does not prove it.

## Files

| File | Rows | Holds |
|---|---|---|
| `event_queue.tsv` | 4 | for each word: its address, its field, its width in bytes, the number of reads, whether they agree, and its value |

The fields are `spe_id` (the object's +8), `queue` (the object's +96),
`first_event` (the queue's +72) and `last_event` (the queue's +80).
