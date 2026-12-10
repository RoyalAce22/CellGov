"""Per-class coverage map of the fixed-point shift forms (slw, srw, sld, srd,
sraw, srawi, srad, sradi and their record forms) in committed PPU sweeps,
read from their console captures.

Every single-word case of every table under tests/micro/ppu/ (or of the
tables named on the command line) whose word is a shift is decoded from
the word itself; the result, CR0 and XER CA are recomputed from the inputs
and compared with the console's run 0, and run 0 with run 1.

covmap_shift.py --original|--diff|--emit <src> runs the operand-level
modes of opdiff.py, family shift."""
import os, struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family shift.
    import opdiff
    opdiff.main(["shift"] + sys.argv[1:])
    sys.exit(0)
M64 = (1 << 64) - 1
M32 = 0xFFFFFFFF
CA = 0x20000000

# X-form extended opcodes (primary 31), (w >> 1) & 0x3ff.
XO = {24: "slw", 536: "srw", 27: "sld", 539: "srd",
      792: "sraw", 824: "srawi", 794: "srad"}


def tables():
    if len(sys.argv) > 1:
        return sys.argv[1:]
    out = []
    for t in sorted(os.listdir(ROOT)):
        if os.path.exists(ROOT + t + "/cases.tsv") and \
                os.path.exists(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin"):
            out.append(t)
    return out


def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" in kv:
            k, v = kv.split("=", 1)
            try:
                d[k] = int(v, 16) if v.startswith("0x") else int(v)
            except ValueError:
                pass
    return d


def s64(x):
    return x - (1 << 64) if x >> 63 else x


def decode(w):
    """(name, rc, rs, ra, rb or None, sh or None)."""
    if w >> 26 != 31:
        return None
    rs, ra, f3 = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
    rc = w & 1
    if (w >> 2) & 0x1FF == 413:
        return "sradi", rc, rs, ra, None, (((w >> 1) & 1) << 5) | f3
    name = XO.get((w >> 1) & 0x3FF)
    if name is None:
        return None
    if name == "srawi":
        return name, rc, rs, ra, None, f3
    return name, rc, rs, ra, f3, None


def compute(f, s, b, sh):
    """Returns (result, ca or None, count, width). The count is RB's low
    6 bits for word forms and low 7 bits for doubleword forms."""
    word = f in ("slw", "srw", "sraw", "srawi")
    width = 32 if word else 64
    if sh is not None:
        n = sh
    else:
        n = b & (0x3F if word else 0x7F)
    if f in ("slw", "srw"):
        lo = s & M32
        if n >= 32:
            return 0, None, n, width
        return ((lo << n) & M32 if f == "slw" else lo >> n), None, n, width
    if f in ("sld", "srd"):
        if n >= 64:
            return 0, None, n, width
        return ((s << n) & M64 if f == "sld" else s >> n), None, n, width
    if word:
        v = s & M32
        sv = v - (1 << 32) if v >> 31 else v
        neg = sv < 0
        if n >= 32:
            return (M64 if neg else 0), int(neg), n, width
        out = (sv >> n) & M64
        lost = v & ((1 << n) - 1)
        return out, int(neg and lost != 0), n, width
    sv = s64(s)
    neg = sv < 0
    if n >= 64:
        return (M64 if neg else 0), int(neg), n, width
    lost = s & ((1 << n) - 1)
    return (sv >> n) & M64, int(neg and lost != 0), n, width


def count_class(n, width, imm):
    if n == 0:
        return "0"
    if n == 1:
        return "1"
    if n == width - 1:
        return "width-1"
    if n < width:
        return "mid"
    if imm:
        return "?"
    if n == width:
        return "=width"
    return ">width"


cls = collections.defaultdict(lambda: collections.defaultdict(int))
skipped = collections.defaultdict(int)
for t in tables():
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    if not 0 <= len(fr) - (16 + 128 * len(rows)) <= 8:
        continue  # not a case-table capture
    for i, r in enumerate(rows):
        if len(r) < 5:
            continue
        words = [x for x in r[2].split(",") if x]
        ds = [decode(int(x, 16)) for x in words]
        if not any(ds):
            continue
        if len(words) != 1:
            skipped["multiword:" + t] += 1
            continue
        f, rc, rs, ra, rb, sh = ds[0]
        name = f + ("." if rc else "")
        inp = parse_inputs(r[3])
        if "mem" in inp:
            skipped["mem:" + t] += 1
            continue
        s = inp.get("r%d" % rs, 0) & M64
        b = inp.get("r%d" % rb, 0) & M64 if rb is not None else 0
        want, ca, n, width = compute(f, s, b, sh)
        rec = r[4].split(",")
        if "r%d" % ra not in rec:
            skipped["dest_not_recorded:" + t] += 1
            continue
        slot = rec.index("r%d" % ra)
        base = 24 + 128 * i
        run0, run1 = fr[base:base + 64], fr[base + 64:base + 128]
        res, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
        xer, = struct.unpack(">Q", run0[32:40])
        cr, = struct.unpack(">I", run0[40:44])
        crin, xin = inp.get("cr", 0), inp.get("xer", 0)
        so = (xin >> 31) & 1
        c = cls[name]
        c["cases"] += 1
        c["table:" + t] += 1
        if run0[:48] != run1[:48]:
            c["runs_differ!"] += 1
        if res != want:
            c["RESULT_MISMATCH!"] += 1
        if ca is None:
            if (xer & 0xE0000000) != (xin & 0xE0000000):
                c["xer_changed!"] += 1
            if xin & CA:
                c["ca_in_set_kept"] += 1
        else:
            got = (xer >> 29) & 1
            if got != ca:
                c["CA_MISMATCH!"] += 1
            if (xer & 0xC0000000) != (xin & 0xC0000000):
                c["so_ov_changed!"] += 1
            c["ca_out=%d" % ca] += 1
            c["ca_in=%d" % ((xin >> 29) & 1)] += 1
            if (xin >> 29) & 1 and not ca:
                c["ca_in1_cleared"] += 1
            if not (xin >> 29) & 1 and ca:
                c["ca_in0_set"] += 1
            sgn = (s >> 31) & 1 if width == 32 else s >> 63
            if sgn and n and n < width and not ca:
                c["neg_no_ones_lost(ca0)"] += 1
            if sgn and n >= width:
                c["neg_count_ge_width(ca1)"] += 1
            if not sgn and n >= width:
                c["pos_count_ge_width"] += 1
            if sgn and n == 0:
                c["neg_count0(ca0)"] += 1
            if width == 32 and ((s >> 31) & 1) != (s >> 63):
                c["low_sign_differs_from_rs63"] += 1
        c["so_in=%d" % so] += 1
        c["cr_in_zero" if crin == 0 else "cr_in_preset"] += 1
        c["count=" + count_class(n, width, rb is None)] += 1
        if rb is not None:
            field = 0x3F if width == 32 else 0x7F
            if b & ~field & M64:
                c["rb_bits_above_field"] += 1
                if n < width:
                    c["rb_bits_above_field_count_in_range"] += 1
            if width == 32 and (b & 0x40) and n < 32:
                c["word_rb_bit6_set_ignored"] += 1
            if width == 64 and (b & 0x40) and not (b & 0x3F):
                c["dword_rb_0x40_exact"] += 1
            if width == 64 and (b & 0x40) and (b & 0x3F):
                c["dword_rb_bit6_with_low6"] += 1
            if width == 32 and (b & 0x20) and (b & 0x1F):
                c["word_rb_bit5_with_low5"] += 1
            if rb == rs:
                c["rb_is_rs_register"] += 1
        else:
            c["sh=%d" % sh if sh in (0, 1, 31, 32, 63) else "sh=other"] += 1
        if width == 32 and s >> 32:
            c["rs_upper_nonzero(ignored)"] += 1
        if s == 0:
            c["rs_zero"] += 1
        if s == M64:
            c["rs_all_ones"] += 1
        if s and s & (s - 1) == 0:
            c["rs_single_bit"] += 1
        if s >> 32 and not s & M32:
            c["rs_upper_word_only"] += 1
        if s & M32 and not s >> 32:
            c["rs_lower_word_only"] += 1
        if s >> 63:
            c["rs_sign_set"] += 1
        if (s >> 31) & 1:
            c["rs_low_sign_set"] += 1
        if s >> 32 and s & M32 and s != M64:
            c["rs_both_words_mixed"] += 1
        if want == 0 and s:
            c["res_zero_rs_nonzero"] += 1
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
            if want & M32 == 0 and want:
                c["res_lo0_hi_nonzero"] += 1
            if (want >> 31 & 1) != (want >> 63):
                c["res_lo_sign_differs_from_64"] += 1
        else:
            if cr != crin:
                c["CR_CHANGED_NO_RC!"] += 1
            if crin:
                c["cr_preset_kept_no_rc"] += 1

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-38s %d" % (k, cls[f][k]))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
