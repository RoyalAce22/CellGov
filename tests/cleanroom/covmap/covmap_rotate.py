"""Per-class coverage map of the fixed-point rotate forms (rlwinm, rlwnm,
rlwimi, rldicl, rldicr, rldic, rldimi, rldcl, rldcr and their record forms)
in committed PPU sweeps, read from their console captures.

Every single-word case of every table under tests/micro/ppu/ (or of the
tables named on the command line) whose word is a rotate is decoded from
the word itself; the result and CR0 are recomputed from the inputs and
compared with the console's run 0, and run 0 with run 1.

covmap_rotate.py --original|--diff|--emit <src> runs the operand-level
modes of opdiff.py, family rotate."""
import os, struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family rotate.
    import opdiff
    opdiff.main(["rotate"] + sys.argv[1:])
    sys.exit(0)
M64 = (1 << 64) - 1
M32 = 0xFFFFFFFF

# The parameter combinations the original exercises, per form (Rc ignored).
ORIG_RLW_TRIPLES = [(0, 0, 0), (1, 1, 0), (31, 31, 0), (1, 0, 1), (31, 1, 1),
                    (0, 31, 1), (31, 0, 31), (0, 1, 31), (1, 31, 31)]
ORIG_IMM = [(s, m) for s in (0, 1, 63) for m in (0, 1, 63)]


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


def rotl64(x, n):
    n &= 63
    return ((x << n) | (x >> (64 - n))) & M64 if n else x


def rotl32(x, n):
    x &= M32
    return rotl64(x | (x << 32), n)


def mask(mb, me):
    """IBM bit numbering: bit 0 is the most significant of 64."""
    def ones_from(b):  # bits b..63
        return M64 >> b
    if mb <= me:
        return ones_from(mb) & ~(ones_from(me + 1) if me < 63 else 0) & M64
    return (ones_from(mb) | (~ones_from(me + 1) & M64 if me < 63 else M64)) & M64


def decode(w):
    po = w >> 26
    rs, ra, f3 = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
    rc = w & 1
    if po in (20, 21, 23):
        mb, me = (w >> 6) & 31, (w >> 1) & 31
        name = {20: "rlwimi", 21: "rlwinm", 23: "rlwnm"}[po]
        if po == 23:
            return name, rc, rs, ra, f3, None, mb, me
        return name, rc, rs, ra, None, f3, mb, me
    if po == 30:
        xo3 = (w >> 2) & 7
        if xo3 < 4:
            fld = (w >> 5) & 63
            m6 = ((fld & 1) << 5) | (fld >> 1)
            sh = (((w >> 1) & 1) << 5) | f3
            name = ["rldicl", "rldicr", "rldic", "rldimi"][xo3]
            return name, rc, rs, ra, None, sh, m6, m6
        xo4 = (w >> 1) & 15
        if xo4 in (8, 9):
            fld = (w >> 5) & 63
            m6 = ((fld & 1) << 5) | (fld >> 1)
            return ["rldcl", "rldcr"][xo4 - 8], rc, rs, ra, f3, None, m6, m6
    return None


def compute(f, s, b, ra_in, sh, mb, me):
    """Returns (result, mask, effective shift)."""
    if f.startswith("rlw"):
        n = (b & 31) if f == "rlwnm" else sh
        r = rotl32(s, n)
        m = mask(mb + 32, me + 32)
    else:
        n = (b & 63) if f in ("rldcl", "rldcr") else sh
        r = rotl64(s, n)
        if f in ("rldicl", "rldcl"):
            m = mask(mb, 63)
        elif f in ("rldicr", "rldcr"):
            m = mask(0, me)
        else:  # rldic, rldimi
            m = mask(mb, 63 - sh)
    if f in ("rlwimi", "rldimi"):
        return ((r & m) | (ra_in & ~m)) & M64, m, n
    return r & m, m, n


def mask_shape(m):
    if m == M64:
        return "all_ones"
    if m == 0:
        return "zero"
    if m & (m - 1) == 0:
        return "single_bit"
    # contiguous (no wrap) when the ones form one run
    low = m & -m
    if ((m + low) & m) == 0:
        return "contiguous"
    return "wrap"


cls = collections.defaultdict(lambda: collections.defaultdict(int))
params = collections.defaultdict(set)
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
        f, rc, rs, ra, rb, sh, mb, me = ds[0]
        name = f + ("." if rc else "")
        inp = parse_inputs(r[3])
        if "mem" in inp:
            skipped["mem:" + t] += 1
            continue
        s = inp.get("r%d" % rs, 0) & M64
        b = inp.get("r%d" % rb, 0) & M64 if rb is not None else 0
        ra_in = inp.get("r%d" % ra, 0) & M64
        want, m, n = compute(f, s, b, ra_in, sh, mb, me)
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
        if (xer & 0xE0000000) != (xin & 0xE0000000):
            c["xer_changed!"] += 1
        c["so_in=%d" % so] += 1
        c["cr_in_zero" if crin == 0 else "cr_in_preset"] += 1
        c["mask=" + mask_shape(m)] += 1
        if f.startswith("rlw"):
            params[name].add((n if rb is None else None, mb, me))
            if rb is None:
                params[name + ":triple"].add((sh, mb, me))
            else:
                params[name + ":mbme"].add((mb, me))
            if mb > me:
                c["mb_gt_me(wrap)"] += 1
            if mb == me:
                c["mb_eq_me"] += 1
            if s >> 32:
                c["rs_upper_nonzero(ignored)"] += 1
            if (m >> 32) and (want >> 32) and f != "rlwimi":
                c["result_upper_from_replica"] += 1
            if f == "rlwimi" and (m >> 32) and (want >> 32) != (ra_in >> 32):
                c["result_upper_from_replica"] += 1
            if rb is None:
                c["sh=%s" % (sh if sh in (0, 1, 16, 31) else "other")] += 1
        else:
            if rb is None:
                params[name + ":shm"].add((sh, mb))
            else:
                params[name + ":m"].add(mb)
            c["sh_or_shift=%s" % ("0" if n == 0 else "63" if n == 63 else
                                  "1" if n == 1 else "32" if n == 32 else "other")] += 1
        if rb is not None:
            width = 31 if f == "rlwnm" else 63
            c["rb_shift=%s" % ("0" if n == 0 else "max" if n == width else "mid")] += 1
            if b & ~width & M64:
                c["rb_high_bits_ignored"] += 1
            if (b & ~width & M64) and n == 0:
                c["rb_high_bits_with_shift0"] += 1
            if rb == rs:
                c["rb_is_rs_register"] += 1
        if f in ("rlwimi", "rldimi"):
            if ra_in & ~m & M64:
                c["ra_bits_kept_outside_mask"] += 1
            if (ra_in & m) != (want & m):
                c["ra_bits_replaced_inside_mask"] += 1
            if ra_in == 0:
                c["ra_in_zero"] += 1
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
        if s >> 32 and s & M32 and s != M64:
            c["rs_both_words_mixed"] += 1
        if want == 0:
            c["res_zero"] += 1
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
        print("   %-34s %d" % (k, cls[f][k]))

print("\noriginal parameter combinations not observed, per form:")
for dot in ("", "."):
    for f in ("rlwinm", "rlwimi"):
        miss = [t for t in ORIG_RLW_TRIPLES if t not in params[f + dot + ":triple"]]
        print("  %-8s sh,mb,me missing %s" % (f + dot, miss))
    miss = [(a, b) for a in (0, 1, 31) for b in (0, 1, 31)
            if (a, b) not in params["rlwnm" + dot + ":mbme"]]
    print("  %-8s mb,me missing %s" % ("rlwnm" + dot, miss))
    for f in ("rldicl", "rldicr", "rldic", "rldimi"):
        miss = [t for t in ORIG_IMM if t not in params[f + dot + ":shm"]]
        print("  %-8s sh,mb|me missing %s" % (f + dot, miss))
    for f in ("rldcl", "rldcr"):
        miss = [x for x in (0, 1, 63) if x not in params[f + dot + ":m"]]
        print("  %-8s mb|me missing %s" % (f + dot, miss))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
