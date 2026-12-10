"""Per-class coverage map of the floating-point compares fcmpu and fcmpo
in committed PPU probes, read from their console captures.

Sources:
- every single-word fcmpu/fcmpo case of the case tables named on the
  command line (names under tests/micro/ppu/);
- the C probes ppu_fcmp_status (CR and FPSCR per case) and
  ppu_fp_enabled_results (its fcmpo cases: FPSCR only), decoded from
  their payload layouts.

For each case the decoder recomputes, from the operands, the FPSCR and
the CR on entry:
- the target CR field BF (LT, GT, EQ or UN), every other CR field kept;
- FPCC set to the same four bits; C, FR, FI and every other FPSCR bit
  kept;
- VXSNAN for an SNaN operand (both forms); for fcmpo, VXVC for an SNaN
  operand when VE=0 and for a QNaN operand otherwise [PPC-Book1 p:119];
- FX when a new exception bit is set, the VX summary and FEX;
- XER unchanged (case tables only).
It compares them with the console's run 0, and run 0 with run 1, and
tallies the classes.

Usage: python covmap_fpcmp.py [-v] <table> [<table> ...]
       covmap_fpcmp.py --original|--diff|--emit <src> runs the
       operand-level modes of opdiff.py, family fpcmp."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family fpcmp.
    import opdiff
    opdiff.main(["fpcmp"] + sys.argv[1:])
    sys.exit(0)
M64 = (1 << 64) - 1


def B(n):
    return 1 << (31 - n)


FX, FEX, VX = B(0), B(1), B(2)
VXSNAN, VXVC = B(7), B(12)
VX_ALL = B(7) | B(8) | B(9) | B(10) | B(11) | B(12) | B(21) | B(22) | B(23)
OX, UX, ZX, XX = B(3), B(4), B(5), B(6)
VE, OE, UE, ZE, XE, NI = B(24), B(25), B(26), B(27), B(28), B(29)
FPCC = 0xF << 12
BITNAMES = ["FX", "FEX", "VX", "OX", "UX", "ZX", "XX", "VXSNAN", "VXISI",
            "VXIDI", "VXZDZ", "VXIMZ", "VXVC", "FR", "FI", "C", "FL", "FG",
            "FE", "FU", "r20", "VXSOFT", "VXSQRT", "VXCVI", "VE", "OE", "UE",
            "ZE", "XE", "NI", "RN0", "RN1"]
CRN = {8: "LT", 4: "GT", 2: "EQ", 1: "UN"}


def cls_of(bits):
    neg = "-" if bits >> 63 else "+"
    e = (bits >> 52) & 0x7FF
    f = bits & ((1 << 52) - 1)
    if e == 0x7FF:
        if not f:
            return neg + "inf"
        return "qnan" if f >> 51 else "snan"
    if e == 0:
        return neg + ("zero" if f == 0 else "den")
    return neg + "norm"


def value(bits):
    """Ordering key of a non-NaN double (zeros equal)."""
    neg = bits >> 63
    mag = bits & ~(1 << 63)
    if mag == 0:
        return 0
    return -mag if neg else mag


def model(form, a, b, fpscr_in, crin, bf):
    ca, cb = cls_of(a), cls_of(b)
    nan = ca in ("qnan", "snan") or cb in ("qnan", "snan")
    snan = "snan" in (ca, cb)
    if nan:
        c = 1
    else:
        va, vb = value(a), value(b)
        c = 8 if va < vb else 4 if va > vb else 2
    exc = 0
    if snan:
        exc |= VXSNAN
        if form == "fcmpo" and not fpscr_in & VE:
            exc |= VXVC
    elif nan and form == "fcmpo":
        exc |= VXVC
    fpscr = (fpscr_in & ~FPCC) | (c << 12)
    if exc & ~fpscr_in:
        fpscr |= FX
    fpscr |= exc
    fpscr &= ~VX
    if fpscr & VX_ALL:
        fpscr |= VX
    fex = ((fpscr & VX) and (fpscr & VE)) or ((fpscr & OX) and (fpscr & OE)) or \
        ((fpscr & UX) and (fpscr & UE)) or ((fpscr & ZX) and (fpscr & ZE)) or \
        ((fpscr & XX) and (fpscr & XE))
    fpscr = (fpscr & ~FEX) | (FEX if fex else 0)
    sh = 28 - 4 * bf
    cr = None if crin is None else (crin & ~(0xF << sh)) | (c << sh)
    return c, cr, fpscr, exc


def diffbits(a, b):
    d = a ^ b
    return "+".join(BITNAMES[i] for i in range(32) if d & B(i))


tally = collections.defaultdict(lambda: collections.defaultdict(int))
pairs = collections.defaultdict(lambda: collections.defaultdict(set))
mism = collections.defaultdict(int)
skipped = collections.defaultdict(int)
VERBOSE = "-v" in sys.argv
shown = [0]


def judge(src, form, a, b, fpscr_in, crin, bf, cr, fpscr, xer_ok=True, runs_eq=True):
    c, ecr, efp, exc = model(form, a, b, fpscr_in, crin, bf)
    t = tally[form]
    t["cases"] += 1
    t["src:" + src.split("#")[0]] += 1
    ca, cb = cls_of(a), cls_of(b)
    pairs[form][(ca, cb)].add(CRN[c])
    t["result=" + CRN[c]] += 1
    t["bf=cr%d" % bf] += 1
    ve = "VE=1" if fpscr_in & VE else "VE=0"
    if "snan" in (ca, cb):
        k = "snan"
    elif "qnan" in (ca, cb):
        k = "qnan"
    else:
        k = "ordered"
    t["%s,%s,raises=%s" % (k, ve, "+".join(n for n, m in (("VXSNAN", VXSNAN), ("VXVC", VXVC)) if exc & m) or "none")] += 1
    if ca == "snan" and cb == "snan" or {ca, cb} == {"snan", "qnan"}:
        t["two_nans:%s/%s" % (ca, cb)] += 1
    if fpscr_in & VX_ALL:
        t["sticky_vx_preset_on_entry"] += 1
        if exc & fpscr_in == exc and exc:
            t["exception_already_set(no_new_FX)"] += 1
    if fpscr_in & FX:
        t["fx_preset_on_entry"] += 1
    if fpscr_in & (B(13) | B(14) | B(15)):
        t["fr_fi_c_preset_on_entry"] += 1
    if fpscr_in & FPCC:
        t["fpcc_preset_on_entry"] += 1
    if efp & FEX:
        t["fex=1"] += 1
    if exc & ~fpscr_in:
        t["fx_set_by_new_exception"] += 1
    if crin is not None:
        others = crin & ~(0xF << (28 - 4 * bf))
        t["cr_other_fields=" + ("nonzero" if others else "zero")] += 1
        t["cr_target_preset=%x" % ((crin >> (28 - 4 * bf)) & 0xF)] += 0
        if (crin >> (28 - 4 * bf)) & 0xF != c:
            t["cr_target_preset_differs"] += 1
    else:
        t["cr_not_observed"] += 1
    why = []
    if cr is not None and ecr is not None and cr != ecr:
        why.append("cr(got %08x want %08x)" % (cr, ecr))
    if fpscr != efp:
        why.append("fpscr(%s)" % diffbits(fpscr, efp))
    if not xer_ok:
        why.append("xer_changed")
    if not runs_eq:
        why.append("runs_differ")
    if why:
        mism[form + ":" + why[0].split("(")[0]] += 1
        if VERBOSE and shown[0] < 20:
            shown[0] += 1
            print("  MISMATCH %s %s a=%016x b=%016x fpscr_in=%08x crin=%s cr=%s fpscr=%08x: %s"
                  % (src, form, a, b, fpscr_in, crin and "%08x" % crin, cr and "%08x" % cr, fpscr, "; ".join(why)))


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


def decode(w):
    if w >> 26 != 63:
        return None
    xo = (w >> 1) & 0x3FF
    form = {0: "fcmpu", 32: "fcmpo"}.get(xo)
    if form is None:
        return None
    return form, (w >> 23) & 7, (w >> 16) & 31, (w >> 11) & 31


for t in [x for x in sys.argv[1:] if x != "-v"]:
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    if not 0 <= len(fr) - (16 + 128 * len(rows)) <= 8:
        skipped["not_case_table:" + t] += 1
        continue
    for i, r in enumerate(rows):
        words = [int(x, 16) for x in r[2].split(",") if x]
        ds = [decode(w) for w in words]
        if not any(ds):
            continue
        if len(words) != 1:
            skipped["multiword:" + t] += 1
            continue
        form, bf, fa, fb = ds[0]
        inp = parse_inputs(r[3])
        base = 24 + 128 * i
        run0, run1 = fr[base:base + 64], fr[base + 64:base + 128]
        xer, = struct.unpack(">Q", run0[32:40])
        cr, = struct.unpack(">I", run0[40:44])
        fpscr, = struct.unpack(">I", run0[52:56])
        judge(t, form, inp.get("f%d" % fa, 0) & M64, inp.get("f%d" % fb, 0) & M64,
              inp.get("fpscr", 0) & 0xFFFFFFFF, inp.get("cr", 0) & 0xFFFFFFFF, bf, cr, fpscr,
              xer_ok=(xer == inp.get("xer", 0)), runs_eq=(run0 == run1))

# ppu_fcmp_status: words 2.. are (CR, FPSCR) pairs; target CR6, CR cleared.
ONE, TWO, N1, N2 = 0x3FF0000000000000, 0x4000000000000000, 0xBFF0000000000000, 0xC000000000000000
QN, SN, DEN = 0x7FF8000000000000, 0x7FF0000000000001, 0x0000000000000001
PINF, NINF = 0x7FF0000000000000, 0xFFF0000000000000
st = open(ROOT + "ppu_fcmp_status/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()[8:]
sw = struct.unpack(">%dI" % (len(st) // 4), st)
prev = None
for k, (form, a, b, pre) in enumerate([
        ("fcmpu", ONE, TWO, 0), ("fcmpu", TWO, ONE, 0), ("fcmpu", 0, 1 << 63, 0),
        ("fcmpu", N2, N1, 0), ("fcmpu", N1, DEN, 0), ("fcmpu", QN, ONE, 0),
        ("fcmpu", ONE, SN, 0), ("fcmpo", QN, ONE, 0), ("fcmpo", SN, ONE, 0),
        ("fcmpu", ONE, SN, "prev_less_fx"), ("fcmpu", ONE, TWO, 0x0007F000),
        ("fcmpo", QN, ONE, 0x00070000), ("fcmpo", ONE, ONE, 0), ("fcmpo", NINF, PINF, 0)]):
    cr, fp = sw[2 + 2 * k], sw[3 + 2 * k]
    if pre == "prev_less_fx":
        pre = prev & ~FX
    judge("ppu_fcmp_status#%d" % k, form, a, b, pre, 0, 6, cr, fp)
    prev = fp

# ppu_fp_enabled_results: 11-word cases from word 3; op 26 is fcmpo into CR1.
er = open(ROOT + "ppu_fp_enabled_results/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()[8:]
ew = struct.unpack(">%dI" % (len(er) // 4), er)
for k in range(ew[2]):
    at = 3 + 11 * k
    if ew[at] != 26:
        continue
    a = (ew[at + 2] << 32) | ew[at + 3]
    b = (ew[at + 4] << 32) | ew[at + 5]
    judge("ppu_fp_enabled_results#%d" % k, "fcmpo", a, b, ew[at + 1], None, 1, None, ew[at + 10])

for f in sorted(tally):
    print(f)
    for k in sorted(tally[f]):
        if tally[f][k]:
            print("   %-46s %d" % (k, tally[f][k]))
CL = ["+zero", "-zero", "+den", "-den", "+norm", "-norm", "+inf", "-inf", "qnan", "snan"]
for f in sorted(pairs):
    print("pair matrix %s (rows FRA, columns FRB; results seen)" % f)
    print("   %-6s " % "" + " ".join("%-6s" % c for c in CL))
    for ra in CL:
        print("   %-6s " % ra + " ".join("%-6s" % ("/".join(sorted(pairs[f].get((ra, cb), ()))) or ".") for cb in CL))
print("mismatches:", dict(mism) if mism else 0)
for k in sorted(skipped):
    print("skipped", k, skipped[k])
