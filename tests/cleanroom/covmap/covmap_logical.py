"""Per-class coverage map of the fixed-point logical, count-leading-zeros and
sign-extend forms in committed PPU sweeps, read from their console captures.

Each single-word case is decoded from its instruction word; the result and
CR0 are recomputed from the inputs and compared with the console's run 0
(and run 0 with run 1).

Usage: covmap_logical.py <table> ...; covmap_logical.py
--original|--diff|--emit <src> runs the operand-level modes of opdiff.py,
family logical."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family logical.
    import opdiff
    opdiff.main(["logical"] + sys.argv[1:])
    sys.exit(0)
TABLES = sys.argv[1:]
M64 = (1 << 64) - 1
M32 = 0xFFFFFFFF

XO = {28: "and", 60: "andc", 124: "nor", 284: "eqv", 316: "xor", 412: "orc",
      444: "or", 476: "nand", 26: "cntlzw", 58: "cntlzd", 922: "extsh",
      954: "extsb", 986: "extsw"}
DPO = {24: "ori", 25: "oris", 26: "xori", 27: "xoris", 28: "andi.", 29: "andis."}
BIN = {"and", "andc", "nor", "eqv", "xor", "orc", "or", "nand"}
UNARY = {"cntlzw", "cntlzd", "extsh", "extsb", "extsw"}
MNEM = {"and", "andc", "andi", "andis", "nand", "nor", "not", "or", "orc", "ori",
        "oris", "mr", "xor", "xori", "xoris", "eqv", "cntlzw", "cntlzd", "extsb",
        "extsh", "extsw", "nop"}


def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" in kv:
            k, v = kv.split("=", 1)
            d[k] = int(v, 16) if v.startswith("0x") else int(v)
    return d


def s64(x):
    return x - (1 << 64) if x >> 63 else x


def sext(x, bits):
    x &= (1 << bits) - 1
    return (x - (1 << bits) if x >> (bits - 1) else x) & M64


def clz(x, bits):
    n = 0
    for b in range(bits - 1, -1, -1):
        if x >> b & 1:
            break
        n += 1
    return n


def decode(word):
    po = word >> 26
    rs, ra, rb = (word >> 21) & 31, (word >> 16) & 31, (word >> 11) & 31
    if po == 31:
        f = XO.get((word >> 1) & 0x3FF)
        if f is None:
            return None
        return f, word & 1, rs, ra, rb, None
    if po in DPO:
        f = DPO[po]
        return f, 1 if f.endswith(".") else 0, rs, ra, None, word & 0xFFFF
    return None


def compute(f, a, b, ui):
    if f == "and":  return a & b
    if f == "andc": return a & ~b & M64
    if f == "nor":  return ~(a | b) & M64
    if f == "eqv":  return ~(a ^ b) & M64
    if f == "xor":  return a ^ b
    if f == "orc":  return (a | (~b & M64))
    if f == "or":   return a | b
    if f == "nand": return ~(a & b) & M64
    if f == "cntlzw": return clz(a & M32, 32)
    if f == "cntlzd": return clz(a, 64)
    if f == "extsb": return sext(a, 8)
    if f == "extsh": return sext(a, 16)
    if f == "extsw": return sext(a, 32)
    if f == "ori":  return a | ui
    if f == "oris": return a | (ui << 16)
    if f == "xori": return a ^ ui
    if f == "xoris": return a ^ (ui << 16)
    if f == "andi.": return a & ui
    if f == "andis.": return a & (ui << 16)
    raise ValueError(f)


cls = collections.defaultdict(lambda: collections.defaultdict(int))
combos = collections.defaultdict(set)
skipped = collections.defaultdict(int)
for t in TABLES:
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    assert 0 <= len(fr) - (16 + 128 * len(rows)) <= 8, (t, len(fr), len(rows))
    for i, r in enumerate(rows):
        m = r[1].split(" ")[0].rstrip(".")
        if m not in MNEM:
            continue
        words = r[2].split(",")
        if len(words) != 1:
            skipped["multiword:" + t] += 1
            continue
        d = decode(int(words[0], 16))
        if d is None:
            skipped["undecoded:" + r[1]] += 1
            continue
        f, rc, rs, ra, rb, ui = d
        name = f + ("." if rc and not f.endswith(".") else "")
        inp = parse_inputs(r[3])
        a = inp.get("r%d" % rs, 0) & M64
        b = inp.get("r%d" % rb, 0) & M64 if rb is not None else 0
        want = compute(f, a, b, ui) & M64
        rec = r[4].split(",")
        if "r%d" % ra not in rec:
            skipped["dest_not_recorded:" + t] += 1
            continue
        slot = rec.index("r%d" % ra)
        base = 24 + 128 * i
        run0 = fr[base:base + 64]
        run1 = fr[base + 64:base + 128]
        res, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
        xer, = struct.unpack(">Q", run0[32:40])
        cr, = struct.unpack(">I", run0[40:44])
        crin = inp.get("cr", 0)
        xin = inp.get("xer", 0)
        so = (xin >> 31) & 1
        c = cls[name]
        c["cases"] += 1
        c["table:" + t] += 1
        if run0[:48] != run1[:48]:
            c["runs_differ!"] += 1
        if res != want:
            c["RESULT_MISMATCH!"] += 1
        if (xer & 0xE0000000) != (xin & 0xE0000000):
            c["xer_changed!"] += 1
        c["so_in=%d" % so] += 1
        c["cr_in_zero" if crin == 0 else "cr_in_preset"] += 1
        if rc:
            sv = s64(want)
            out = "LT" if sv < 0 else ("GT" if sv > 0 else "EQ")
            c["cr0=" + out] += 1
            exp0 = {"LT": 8, "GT": 4, "EQ": 2}[out] | so
            if (cr >> 28) != exp0:
                c["CR0_MISMATCH!"] += 1
            if (cr & 0x0FFFFFFF) != (crin & 0x0FFFFFFF):
                c["other_cr_changed!"] += 1
            if crin & 0x0FFFFFFF:
                c["cr1_7_preset_kept"] += 1
            if (crin >> 28) & 0xF and (crin >> 28) != exp0:
                c["cr0_preset_overwritten"] += 1
            if (want >> 31 & 1) != (want >> 63):
                c["res_lo_sign_differs_from_64"] += 1
        else:
            if cr != crin:
                c["CR_CHANGED_NO_RC!"] += 1
            if crin:
                c["cr_preset_kept_no_rc"] += 1
        if want == 0:
            c["res_zero"] += 1
        if want & M32 == 0 and want:
            c["res_lo0_hi_nonzero"] += 1
        if want >> 32 == 0 and want:
            c["res_hi0_lo_nonzero"] += 1
        if want >> 63:
            c["res_negative"] += 1
        if f in BIN:
            if a == b:
                c["ra_eq_rb_value"] += 1
            if rs == rb:
                c["rs_is_rb_register"] += 1
            for half, sh in (("hi", 32), ("lo", 0)):
                x, y = (a >> sh) & M32, (b >> sh) & M32
                for ab in ((0, 0), (0, 1), (1, 0), (1, 1)):
                    mx = x if ab[0] else ~x & M32
                    my = y if ab[1] else ~y & M32
                    if mx & my:
                        combos[name].add((half, ab))
        if ui is not None:
            c["ui=0x%x" % ui] += 1
            if a >> 32:
                c["rs_upper_word_nonzero"] += 1
            if ui & 0x8000:
                c["ui_bit15_set(zero-extended)"] += 1
        if f in UNARY:
            if f.startswith("cntlz"):
                c["count=%d" % want] += 1
                if f == "cntlzw" and a >> 32 and a & M32 == 0:
                    c["lo0_hi_nonzero_in"] += 1
                if f == "cntlzw" and a >> 32:
                    c["upper_word_ignored_in"] += 1
            else:
                bits = {"extsb": 8, "extsh": 16, "extsw": 32}[f]
                c["sign_bit=%d" % (a >> (bits - 1) & 1)] += 1
                if a >> bits:
                    c["junk_above_field"] += 1
                if a >> bits and (a >> (bits - 1) & 1) == 0:
                    c["junk_above_sign0"] += 1
                if a >> bits and (a >> (bits - 1) & 1):
                    c["junk_above_sign1"] += 1

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-34s %d" % (k, cls[f][k]))
    if f in combos or f.rstrip(".") in BIN:
        print("   %-34s %d of 8" % ("bit_combos_hi_lo", len(combos[f])))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
