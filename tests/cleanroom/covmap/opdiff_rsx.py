"""The RSX driver-queue family of opdiff.py.

  opdiff.py dq --original|--diff <src>

The original sends RSX driver-queue methods (0xe940 + 4 * h for head
slot h) through the command buffer and reads head slot h's flag word in
the driver-info block. The PPU clears the word, sends methods, and
reads the word after a wait. A tuple is (form, the arguments sent since
the last clear, the head slot, the word's value at that clear):

- form `queue`: a wait follows each method, and the original reads the
  flag word after the last one;
- form `pair`: the methods go back to back with no wait between them,
  and the original reads the flag word and the words just below and
  just above it after the wait.

The original's waits are sleeps; a committed probe waits for a set
reference behind the method and then sleeps. The flag word the probe
reads after the sleep is the one compared.

The committed cases are the method records of the captured RSX probes
this module reads (COMMITTED). A probe holds a tuple when its capture
ran every method, the probe cleared the word to the tuple's value, it
sent the tuple's arguments in the tuple's form, and it recorded what the
original reads. A probe that stores a value other than zero into the
word holds the tuple of that value, which the original never presets.

The setup (libgcm's context bring-up through the LV2 sys_rsx calls) and
the sleeps are LV2 behaviour, which no tuple holds.

The script uses only the standard library and is ASCII."""
import collections
import os
import re
import struct

from opdiff import Tup, ROOT, PROFILE

RSX = os.path.join(ROOT, "tests", "micro", "rsx")
COMMITTED = ("rsx_driver_queue_flags", "rsx_driver_queue_chain")
HEADS = 8
ARGS = 32
FLIP_DONE = 0x80000000


def words(probe):
    """The capture's payload as big-endian u32 words, or None."""
    p = os.path.join(RSX, probe, "ps3", PROFILE, "cgov_frame.bin")
    if not os.path.exists(p):
        return None
    with open(p, "rb") as f:
        fr = f.read()
    if fr[:4] != b"CGOV" or struct.unpack(">I", fr[4:8])[0] != len(fr) - 8:
        raise SystemExit("%s: not a frame" % p)
    pay = fr[8:]
    return list(struct.unpack(">%dI" % (len(pay) // 4), pay))


def queue(args, head, preset):
    return Tup("queue", tuple(("a%d" % k, a) for k, a in enumerate(args)),
               (("head", head),), (("preset", preset),))


def pair(args, head, preset):
    return Tup("pair", tuple(("a%d" % k, a) for k, a in enumerate(args)),
               (("head", head),), (("preset", preset),))


def flags_tuples(w):
    """rsx_driver_queue_flags: per head, class 1 (each argument into a
    cleared word), class 2 (32, 37 and 0xffffffff, each into a cleared
    word), class 3 (0 into a word holding the completed-flip bit) and
    class 4 (every argument with no clear after class 3, then 7 again)."""
    per_head = ARGS + 3 + 1 + ARGS + 1
    if w[17] != 0 or w[22] != HEADS * per_head or w[23] != HEADS or w[14] != 1:
        return []
    out = []
    for h in range(HEADS):
        for k in range(ARGS):
            out.append(queue((k,), h, 0))
        for a in (32, 37, 0xFFFFFFFF):
            out.append(queue((a,), h, 0))
        chain = [0]
        out.append(queue(tuple(chain), h, FLIP_DONE))
        for k in list(range(ARGS)) + [7]:
            chain.append(k)
            out.append(queue(tuple(chain), h, FLIP_DONE))
    return out


def chain_tuples(w):
    """rsx_driver_queue_chain: per head, every argument in turn after one
    clear, then 32 and 0xffffffff back to back after a clear."""
    if w[17] != 0 or w[22] != HEADS * (ARGS + 2) or w[23] != HEADS or w[14] != 1:
        return []
    out = []
    for h in range(HEADS):
        for k in range(ARGS):
            out.append(queue(tuple(range(k + 1)), h, 0))
        out.append(pair((32, 0xFFFFFFFF), h, 0))
    return out


READERS = {"rsx_driver_queue_flags": flags_tuples, "rsx_driver_queue_chain": chain_tuples}


class DriverQueue:
    name = "dq"
    vec = False
    preset = "the head's flag word cleared to zero before each run of arguments"
    observe = ("the flag word after each queue form's last method; the flag word "
               "and the words just below and above it after a pair form")

    def committed_text(self):
        got = [p for p in COMMITTED if words(p) is not None]
        return "committed: %d captured RSX probes (%s), profile %s" % (
            len(got), ", ".join(got) or "-", PROFILE)

    def original(self, src):
        heads = re.findall(r"for \(int head = 0; head < (\d+); head\+\+\)", src)
        params = re.findall(r"for \(int parameter = 0; parameter < (\d+);", src)
        invalid = re.findall(r"COMMAND\[1\] = (0x[0-9A-Fa-f]+|\d+);", src)
        if heads != ["8", "8"] or params != ["32", "32"] or invalid != ["32", "0xFFFFFFFF"]:
            raise SystemExit("unread original: heads %s parameters %s invalid %s"
                             % (heads, params, invalid))
        # The order: per head a clear before each of the first loop's
        # methods, then the second loop with no clear between, then a
        # clear and the two invalid arguments with no wait between them.
        body = src[src.index("SCE_DRIVER_QUEUE (0xE940"):]
        marks = [body.index(s) for s in ("FLIP_STATUS(head) = 0x00000000;\n        }",
                                         "// Queueing all at once",
                                         "// Reset status", "// Queue invalid ones")]
        if marks != sorted(marks):
            raise SystemExit("unread original: the loops are out of order")
        out = []
        for h in range(HEADS):
            for p in range(ARGS):
                out.append(queue((p,), h, 0))
            for p in range(ARGS):
                out.append(queue(tuple(range(p + 1)), h, 0))
            out.append(pair((32, 0xFFFFFFFF), h, 0))
        return out

    def index(self):
        held = collections.defaultdict(lambda: [set(), False])
        for probe in COMMITTED:
            w = words(probe)
            if w is None:
                continue
            for t in READERS[probe](w):
                held[t][0].add(probe)
                held[t][1] = True
        return held


FAMILIES = {"dq": DriverQueue()}
