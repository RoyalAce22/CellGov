"""Per-class coverage map of the fixed-point compare forms in committed PPU
sweeps, read from their console captures.

Usage: covmap_cmp.py <table> ...; covmap_cmp.py --original|--diff|--emit
<src> runs the operand-level modes of opdiff.py, family cmp."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family cmp.
    import opdiff
    opdiff.main(["cmp"] + sys.argv[1:])
    sys.exit(0)
TABLES = sys.argv[1:]
M64 = (1 << 64) - 1
FORMS = {"cmpw", "cmpd", "cmplw", "cmpld", "cmpwi", "cmpdi", "cmplwi", "cmpldi",
         "cmp", "cmpi", "cmpl", "cmpli"}


def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" in kv:
            k, v = kv.split("=", 1)
            d[k] = int(v, 16) if v.startswith("0x") else int(v)
    return d


def s64(x):
    return x - (1 << 64) if x >> 63 else x


def s32(x):
    x &= 0xFFFFFFFF
    return x - (1 << 32) if x >> 31 else x


def rel(a, b):
    return "LT" if a < b else ("GT" if a > b else "EQ")


def canon(m, word):
    # Decode the instruction word itself: primary opcode, BF, L.
    po = word >> 26
    bf = (word >> 23) & 7
    L = (word >> 21) & 1
    if po == 11:
        f = "cmpdi" if L else "cmpwi"
    elif po == 10:
        f = "cmpldi" if L else "cmplwi"
    elif po == 31:
        xo = (word >> 1) & 0x3FF
        f = {0: "cmpd" if L else "cmpw", 32: "cmpld" if L else "cmplw"}[xo]
    else:
        raise ValueError(m)
    return f, bf, (word >> 16) & 31, (word >> 11) & 31, word & 0xFFFF


cls = collections.defaultdict(lambda: collections.defaultdict(int))
vals = collections.defaultdict(set)
for t in TABLES:
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    assert 0 <= len(fr) - (16 + 128 * len(rows)) <= 8, (t, len(fr), len(rows))
    for i, r in enumerate(rows):
        m = r[1].split(" ")[0]
        if m not in FORMS:
            continue
        words = r[2].split(",")
        if len(words) != 1:
            cls["multiword:" + t]["n"] += 1
            continue
        f, bf, ra, rb, imm = canon(m, int(words[0], 16))
        inp = parse_inputs(r[3])
        a = inp.get("r%d" % ra, 0)
        word_form = f in ("cmpw", "cmplw", "cmpwi", "cmplwi")
        signed = f in ("cmpw", "cmpd", "cmpwi", "cmpdi")
        if f.endswith("i"):
            b = (imm - 0x10000 if imm & 0x8000 else imm) if signed else imm
            b &= M64
            cls[f]["imm=%d" % (b - (1 << 64) if signed and b >> 63 else b)] += 1
        else:
            b = inp.get("r%d" % rb, 0)
            vals[f].add(b)
        vals[f].add(a)
        base = 24 + 128 * i
        run0 = fr[base:base + 64]
        run1 = fr[base + 64:base + 128]
        cr, = struct.unpack(">I", run0[40:44])
        crin = inp.get("cr", 0)
        xin = inp.get("xer", 0)
        so = (xin >> 31) & 1
        sh = 28 - 4 * bf
        field = (cr >> sh) & 0xF
        if word_form:
            ea, eb = (s32(a), s32(b)) if signed else (a & 0xFFFFFFFF, b & 0xFFFFFFFF)
        else:
            ea, eb = (s64(a), s64(b)) if signed else (a, b)
        want = {"LT": 8, "GT": 4, "EQ": 2}[rel(ea, eb)] | so
        c = cls[f]
        c["cases"] += 1
        c["table:" + t] += 1
        c["bf=%d" % bf] += 1
        c["out=" + rel(ea, eb)] += 1
        c["so_in=%d" % so] += 1
        c["cr_in_zero" if crin == 0 else "cr_in_preset"] += 1
        if run0[40:44] != run1[40:44]:
            c["runs_differ!"] += 1
        if field != want:
            c["MODEL_MISMATCH!"] += 1
        mask = ~(0xF << sh) & 0xFFFFFFFF
        if (cr & mask) != (crin & mask):
            c["other_field_changed!"] += 1
        if (crin >> sh) & 0xF == 0:
            c["target_field_clear_in"] += 1
        if word_form:
            # word and doubleword compare disagree
            da, db = (s64(a), s64(b)) if signed else (a, b)
            if rel(da, db) != rel(ea, eb):
                c["word_vs_dword_differs"] += 1
            if (a >> 32) and (a & 0xFFFFFFFF) == 0:
                c["ra_upper_only"] += 1
        else:
            pass
        # signed vs unsigned disagree (same width)
        if word_form:
            sa, sb, ua, ub = s32(a), s32(b), a & 0xFFFFFFFF, b & 0xFFFFFFFF
        else:
            sa, sb, ua, ub = s64(a), s64(b), a, b
        if rel(sa, sb) != rel(ua, ub):
            c["signed_vs_unsigned_differs"] += 1
        if f.endswith("i") and not signed and imm & 0x8000:
            c["uimm_high_bit_zero_extended"] += 1
        if f.endswith("i") and signed and imm & 0x8000:
            c["simm_negative_sign_extended"] += 1
        if not f.endswith("i") and a == b:
            c["ra_eq_rb_same_value"] += 1

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-34s %d" % (k, cls[f][k]))
for f in sorted(vals):
    print(f, "values:", len(vals[f]), " ".join("%x" % v for v in sorted(vals[f])))
