"""Per-class coverage map of the floating-point conversion forms (frsp,
fctiw, fctiwz, fctid, fctidz, fcfid and their record forms) in committed
PPU microtests, read from their console captures.

Two kinds of source are read:

- case tables (tests/micro/ppu/<t>/cases.tsv with its frame): every
  single-word case whose word is a conversion form is decoded from the word;
- the 11-word C probes that record (operation, FPSCR before, FRA, FRB,
  FRC, FRT, FPSCR after) per case: ppu_fp_convert_modes,
  ppu_fp_enabled_results and ppu_fp_scalar_rules (each operation map
  below is copied from that probe's ppu/main.c header).

For each case the decoder recomputes FRT and the FPSCR from FRB and the
starting FPSCR with exact arithmetic (the rounding mode, sticky bits, FX
on a new exception, the VX and FEX summaries, FR and FI, FPRF for frsp
and fcfid, VXCVI and VXSNAN, saturation, the VE/OE/UE/XE enable effects)
and compares them with the console. The to-integer forms leave FPRF
undefined, so the decoder only tallies it as kept or changed. The fctiw and
fctiwz high word is tallied against the sign extension of the low word.
A record form's CR1 must equal FPSCR bits 0-3 after the instruction, and
no other CR field may change.

Usage: python covmap_fpconv.py [-v]   (reads the fixed source list below)
       covmap_fpconv.py --original|--diff|--emit <src> runs the
       operand-level modes of opdiff.py, family fpconv."""
import struct, sys, collections
from fractions import Fraction

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family fpconv.
    import opdiff
    opdiff.main(["fpconv"] + sys.argv[1:])
    sys.exit(0)
M64 = (1 << 64) - 1
TABLES = ["ppu_fp_unary_select_sweep", "ppu_fp_unary", "ppu_float_edges",
          "ppu_reference_vectors", "ppu_fp_convert_cr1_tiny"]
# probe: (operation map, word +1 is the whole FPSCR (True) or RN only (False))
CPROBES = {
    "ppu_fp_convert_modes": ({1: "fctiw", 2: "fctiwz", 3: "fctid", 4: "fctidz",
                              5: "fcfid", 6: "frsp"}, True),
    "ppu_fp_enabled_results": ({21: "frsp", 22: "fctiw", 23: "fctid"}, True),
    "ppu_fp_scalar_rules": ({9: "frsp"}, False),
}


def B(n):
    return 1 << (31 - n)


FX, FEX, VX, OX, UX, ZX, XX = B(0), B(1), B(2), B(3), B(4), B(5), B(6)
VXSNAN, VXISI, VXIDI, VXZDZ, VXIMZ, VXVC = B(7), B(8), B(9), B(10), B(11), B(12)
FR, FI = B(13), B(14)
FPRF_MASK = 0x1F << 12
VXSOFT, VXSQRT, VXCVI = B(21), B(22), B(23)
VE, OE, UE, ZE, XE, NI = B(24), B(25), B(26), B(27), B(28), B(29)
VX_ALL = VXSNAN | VXISI | VXIDI | VXZDZ | VXIMZ | VXVC | VXSOFT | VXSQRT | VXCVI
EXC = OX | UX | ZX | XX | VX_ALL
BITNAMES = ["FX", "FEX", "VX", "OX", "UX", "ZX", "XX", "VXSNAN", "VXISI",
            "VXIDI", "VXZDZ", "VXIMZ", "VXVC", "FR", "FI", "C", "FL", "FG",
            "FE", "FU", "r20", "VXSOFT", "VXSQRT", "VXCVI", "VE", "OE", "UE",
            "ZE", "XE", "NI", "RN0", "RN1"]
FPRF = {"qnan": 0x11, "-inf": 0x09, "-norm": 0x08, "-den": 0x18, "-zero": 0x12,
        "+zero": 0x02, "+den": 0x14, "+norm": 0x04, "+inf": 0x05}
DBL = (53, -1022, 1023, 1536)
SGL = (24, -126, 127, 192)
X63 = {12: "frsp", 14: "fctiw", 15: "fctiwz", 814: "fctid", 815: "fctidz",
       846: "fcfid"}


def bits_of(f):
    return struct.unpack(">Q", struct.pack(">d", f))[0]


def decode_word(w):
    """(name, rc, frt, frb) or None."""
    if w >> 26 != 63:
        return None
    name = X63.get((w >> 1) & 0x3FF)
    if name is None:
        return None
    return name, w & 1, (w >> 21) & 31, (w >> 11) & 31


class V:
    __slots__ = ("bits", "kind", "neg", "q", "snan")

    def __init__(self, bits):
        self.bits = bits
        self.neg = bool(bits >> 63)
        e = (bits >> 52) & 0x7FF
        f = bits & ((1 << 52) - 1)
        self.snan = False
        self.q = None
        if e == 0x7FF:
            self.kind = "nan" if f else "inf"
            self.snan = bool(f) and not (f >> 51)
        elif e == 0 and f == 0:
            self.kind = "zero"
        else:
            self.kind = "fin"
            m = f if e == 0 else f | (1 << 52)
            ex = (1 if e == 0 else e) - 1075
            self.q = Fraction(m) * (Fraction(2) ** ex)
            if self.neg:
                self.q = -self.q

    def cls(self):
        if self.kind == "nan":
            return "snan" if self.snan else "qnan"
        s = "-" if self.neg else "+"
        if self.kind == "fin":
            return s + ("den" if (self.bits >> 52) & 0x7FF == 0 else "norm")
        return s + self.kind


def ilog2(q):
    e = q.numerator.bit_length() - q.denominator.bit_length()
    if Fraction(2) ** e > q:
        e -= 1
    elif Fraction(2) ** (e + 1) <= q:
        e += 1
    return e


def pack(neg, q):
    if q == 0:
        return (1 << 63) if neg else 0
    b = bits_of(float(q))
    return b | (1 << 63) if neg else b


def round_q(neg, q, fmt, rn, unbounded=False):
    p, emin, emax, _ = fmt
    e = ilog2(q)
    tiny = e < emin
    qe = (max(e, emin) if not unbounded else e) - (p - 1)
    scaled = q / (Fraction(2) ** qe)
    n = scaled.numerator // scaled.denominator
    rem = scaled - n
    up = False
    if rem:
        if rn == 0:
            up = rem > Fraction(1, 2) or (rem == Fraction(1, 2) and n & 1)
        elif rn == 2:
            up = not neg
        elif rn == 3:
            up = neg
    mag = Fraction(n + (1 if up else 0)) * (Fraction(2) ** qe)
    overflow = (not unbounded) and mag >= Fraction(2) ** (emax + 1)
    return {"mag": mag, "inexact": rem != 0, "inc": up, "tiny": tiny,
            "overflow": overflow}


def max_finite(fmt):
    p, emin, emax, _ = fmt
    return (Fraction(2) ** p - 1) * Fraction(2) ** (emax - p + 1)


def fprf_of(bits, fmt):
    v = V(bits)
    c = v.cls()
    if c == "snan":
        c = "qnan"
    if c[1:] in ("norm", "den") and fmt is SGL:
        c = c[0] + ("den" if abs(v.q) < Fraction(2) ** -126 else "norm")
    return FPRF[c]


def finish(fpscr_in, exc, fr, fi, res, fmt, blocked, set_fprf):
    fpscr = fpscr_in & ~(FR | FI)
    fpscr |= exc
    if exc & ~fpscr_in & EXC:
        fpscr |= FX
    if not blocked:
        if set_fprf:
            fpscr = (fpscr & ~FPRF_MASK) | (fprf_of(res, fmt) << 12)
        if fr:
            fpscr |= FR
        if fi:
            fpscr |= FI
    fpscr &= ~VX
    if fpscr & VX_ALL:
        fpscr |= VX
    fex = ((fpscr & VX) and (fpscr & VE)) or ((fpscr & OX) and (fpscr & OE)) or \
        ((fpscr & UX) and (fpscr & UE)) or ((fpscr & ZX) and (fpscr & ZE)) or \
        ((fpscr & XX) and (fpscr & XE))
    return (fpscr & ~FEX) | (FEX if fex else 0)


def to_int(name, b, fpscr_in, info):
    """(result or None when FRT is kept, fpscr). For fctiw[z] the result
    holds only the low word; the high word is tallied separately."""
    w = 32 if name.startswith("fctiw") else 64
    lo, hi = -(1 << (w - 1)), (1 << (w - 1)) - 1
    rn = 1 if name.endswith("z") else fpscr_in & 3
    x = V(b)
    exc = 0
    fr = fi = False
    if x.kind == "nan":
        exc = VXCVI | (VXSNAN if x.snan else 0)
        n = lo
        info["op"] = "snan" if x.snan else "qnan"
    elif x.kind == "inf":
        exc = VXCVI
        n = lo if x.neg else hi
        info["op"] = "-inf" if x.neg else "+inf"
    else:
        q = x.q if x.kind == "fin" else Fraction(0)
        fl = q.numerator // q.denominator
        rem = q - fl
        if rem == 0:
            n = fl
        elif rn == 0:
            n = fl + 1 if rem > Fraction(1, 2) or (rem == Fraction(1, 2) and fl & 1) else fl
        elif rn == 1:
            n = fl + 1 if q < 0 else fl
        elif rn == 2:
            n = fl + 1
        else:
            n = fl
        if rem == Fraction(1, 2):
            info["op"] = "half_tie"
        elif rem != 0:
            info["op"] = "fraction"
        elif x.kind == "zero":
            info["op"] = "-zero" if x.neg else "+zero"
        else:
            info["op"] = "integer"
        if x.kind == "fin" and (x.bits >> 52) & 0x7FF == 0:
            info["op"] = "denormal"
        if q > hi or q < lo:
            info["op"] = "beyond_range_" + ("pos" if q > 0 else "neg")
        elif n > hi or n < lo:
            info["op"] = "rounds_out_of_range_" + ("pos" if n > 0 else "neg")
        elif n in (hi, lo) and x.kind == "fin":
            info["op"] = "rounds_to_range_end"
        if n > hi or n < lo:
            exc = VXCVI
            n = hi if n > hi else lo
        elif rem:
            exc = XX
            fi = True
            fr = abs(n) > abs(q)
    info["exc"] = exc
    blocked = bool(exc & VX_ALL) and bool(fpscr_in & VE)
    fpscr = finish(fpscr_in, exc, fr, fi, None, DBL, blocked, False)
    info["blocked"] = blocked
    return (None if blocked else n & ((1 << w) - 1)), fpscr


def frsp(b, fpscr_in, info):
    x = V(b)
    rn = fpscr_in & 3
    exc = 0
    fr = fi = False
    info["op"] = x.cls()
    if x.kind == "nan":
        exc = VXSNAN if x.snan else 0
        res = (b | (1 << 51)) & ~((1 << 29) - 1)
    elif x.kind in ("inf", "zero"):
        res = b
    else:
        neg = x.q < 0
        mag = -x.q if neg else x.q
        if mag >= Fraction(2) ** 128:
            info["op"] += "_beyond_single_range"
        elif mag < Fraction(2) ** -126:
            info["op"] += "_below_single_normal"
        r = round_q(neg, mag, SGL, rn)
        info["tiny"] = r["tiny"]
        if r["overflow"]:
            exc |= OX
            info["outcome"] = "overflow"
            if fpscr_in & OE:
                r2 = round_q(neg, mag / (Fraction(2) ** 192), SGL, rn, unbounded=True)
                res = pack(neg, r2["mag"])
                fr, fi = r2["inc"], r2["inexact"]
                if r2["inexact"]:
                    exc |= XX
            else:
                exc |= XX
                fi = fr = True
                away = rn == 0 or (rn == 2 and not neg) or (rn == 3 and neg)
                res = (0xFFF0000000000000 if neg else 0x7FF0000000000000) if away \
                    else pack(neg, max_finite(SGL))
        elif r["tiny"] and fpscr_in & UE:
            exc |= UX
            info["outcome"] = "underflow_scaled"
            r2 = round_q(neg, mag * (Fraction(2) ** 192), SGL, rn, unbounded=True)
            res = pack(neg, r2["mag"])
            fr, fi = r2["inc"], r2["inexact"]
            if r2["inexact"]:
                exc |= XX
        else:
            if r["tiny"] and r["inexact"]:
                exc |= UX
                info["outcome"] = "underflow"
            elif r["tiny"]:
                info["outcome"] = "tiny_exact"
            if r["inexact"]:
                exc |= XX
            fr, fi = r["inc"], r["inexact"]
            res = pack(neg, r["mag"])
    info["exc"] = exc
    blocked = bool(exc & VX_ALL) and bool(fpscr_in & VE)
    info["blocked"] = blocked
    # A scaled result (OE or UE enabled) takes the FPRF class of its double value.
    scaled = info.get("outcome") == "underflow_scaled" or (
        info.get("outcome") == "overflow" and fpscr_in & OE)
    fpscr = finish(fpscr_in, exc, fr, fi, res, DBL if scaled else SGL, blocked, True)
    return (None if blocked else res), fpscr


def fcfid(b, fpscr_in, info):
    n = b - (1 << 64) if b >> 63 else b
    rn = fpscr_in & 3
    edges = {0: "zero", 1: "one", -1: "minus_one", (1 << 63) - 1: "int64_max",
             -(1 << 63): "int64_min"}
    info["op"] = edges.get(n, ("above_2^53" if abs(n) > (1 << 53) else "exact") +
                           ("_neg" if n < 0 else "_pos"))
    exc = 0
    fr = fi = False
    if n == 0:
        res = 0
    else:
        r = round_q(n < 0, Fraction(abs(n)), DBL, rn)
        res = pack(n < 0, r["mag"])
        if r["inexact"]:
            exc = XX
        fr, fi = r["inc"], r["inexact"]
    info["exc"] = exc
    info["blocked"] = False
    return res, finish(fpscr_in, exc, fr, fi, res, DBL, False, True)


def diffbits(a, b):
    d = a ^ b
    return "+".join(BITNAMES[i] for i in range(32) if d & B(i))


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


cls = collections.defaultdict(lambda: collections.defaultdict(int))
skipped = collections.defaultdict(int)
shown = collections.defaultdict(int)
VERBOSE = "-v" in sys.argv


def judge(src, label, name, rc, b, fpscr_in, frt_in, res, fpscr, crin, cr):
    form = name + ("." if rc else "")
    c = cls[form]
    c["cases"] += 1
    c["source:" + src] += 1
    if fpscr_in & NI:
        c["ni_mode(not_judged)"] += 1
        return
    info = {}
    if name == "frsp":
        want, wfp = frsp(b, fpscr_in, info)
    elif name == "fcfid":
        want, wfp = fcfid(b, fpscr_in, info)
    else:
        want, wfp = to_int(name, b, fpscr_in, info)
    why = []
    toint = name.startswith("fcti")
    c["rn=%d" % (fpscr_in & 3)] += 1
    en = [n for n, m in (("VE", VE), ("OE", OE), ("UE", UE), ("ZE", ZE), ("XE", XE)) if fpscr_in & m]
    c["enables=" + ("+".join(en) if en else "none")] += 1
    if fpscr_in & (EXC | FX):
        c["fpscr_in_sticky_preset"] += 1
    c["op=" + info["op"]] += 1
    if "outcome" in info:
        c["outcome=" + info["outcome"]] += 1
    for nm, m in (("VXCVI", VXCVI), ("VXSNAN", VXSNAN), ("OX", OX), ("UX", UX), ("XX", XX)):
        if info["exc"] & m:
            c["raises_" + nm] += 1
    if not info["exc"]:
        c["no_exception"] += 1
    for en_name, en_bit, ex_bits in (("VE", VE, VX_ALL), ("OE", OE, OX), ("UE", UE, UX), ("XE", XE, XX)):
        if fpscr_in & en_bit and info["exc"] & ex_bits:
            c["enabled_%s_with_its_exception" % en_name] += 1
    if info["blocked"]:
        c["frt_kept_(VE)"] += 1
        if frt_in is None:
            c["frt_kept_unknown_input"] += 1
        elif res != frt_in:
            why.append("frt_not_kept")
    elif toint and name.startswith("fctiw"):
        if (res & 0xFFFFFFFF) != want:
            why.append("result(got %016x want low %08x)" % (res, want))
        sx = 0xFFFFFFFF if want >> 31 else 0
        c["high_word=" + ("sign_extension" if res >> 32 == sx else "%08x" % (res >> 32))] += 1
    elif res != want:
        why.append("result(got %016x want %016x)" % (res, want))
    mask = ~FPRF_MASK & 0xFFFFFFFF if toint else 0xFFFFFFFF
    if (fpscr ^ wfp) & mask:
        why.append("fpscr(diff %s)" % diffbits(fpscr & mask, wfp & mask))
    if toint:
        c["fprf_" + ("kept" if (fpscr ^ fpscr_in) & FPRF_MASK == 0 else "changed")] += 1
    if wfp & FR:
        c["FR=1"] += 1
    if wfp & FI:
        c["FI=1"] += 1
    if name in ("frsp", "fcfid") and want is not None:
        c["result=" + V(want).cls() + ("_single" if name == "frsp" and V(want).kind == "fin"
                                       and abs(V(want).q) < Fraction(2) ** -126 else "")] += 1
    if cr is not None:
        if rc:
            exp_cr = (crin & ~0x0F000000) | (((fpscr >> 28) & 0xF) << 24)
            cr1 = (fpscr >> 28) & 0xF
            nm = [n for n, m in (("FX", 8), ("FEX", 4), ("VX", 2), ("OX", 1)) if cr1 & m]
            c["cr1=" + ("+".join(nm) if nm else "0")] += 1
            if cr != exp_cr:
                why.append("cr(got %08x want %08x)" % (cr, exp_cr))
        elif cr != crin:
            why.append("cr_changed_no_rc")
    if why:
        c["MISMATCH!:" + why[0].split("(")[0]] += 1
        if VERBOSE and shown[form] < 8:
            shown[form] += 1
            print("  %s %s %s fpscr_in=%08x b=%016x res=%016x fpscr=%08x exp=%08x: %s"
                  % (form, src, label, fpscr_in, b, res, fpscr, wfp, "; ".join(why)))


for t in TABLES:
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    if not 0 <= len(fr) - (16 + 128 * len(rows)) <= 8:
        skipped["not_case_table:" + t] += 1
        continue
    for i, r in enumerate(rows):
        if len(r) < 5:
            continue
        words = [int(x, 16) for x in r[2].split(",") if x]
        ds = [decode_word(w) for w in words]
        if not any(ds):
            continue
        if len(words) != 1:
            skipped["multiword:" + t] += 1
            continue
        name, rc, frt, frb = ds[0]
        inp = parse_inputs(r[3])
        rec = r[4].split(",")
        if "f%d" % frt not in rec:
            skipped["dest_not_recorded:" + t] += 1
            continue
        b = inp.get("f%d" % frb, 0) & M64
        frt_in = b if frt == frb else inp.get("f%d" % frt)
        slot = rec.index("f%d" % frt)
        base = 24 + 128 * i
        run0, run1 = fr[base:base + 64], fr[base + 64:base + 128]
        if run0[:56] != run1[:56]:
            cls[name + ("." if rc else "")]["runs_differ!"] += 1
        res, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
        cr, = struct.unpack(">I", run0[40:44])
        fpscr, = struct.unpack(">I", run0[52:56])
        judge(t, r[0], name, rc, b, inp.get("fpscr", 0) & 0xFFFFFFFF, frt_in, res,
              fpscr, inp.get("cr", 0) & 0xFFFFFFFF, cr)

for p, (ops, whole) in CPROBES.items():
    fr = open(ROOT + p + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()[8:]
    w = struct.unpack(">%dI" % (len(fr) // 4), fr[:len(fr) // 4 * 4])
    n = w[2]
    if w[0] != 0 or 3 + 11 * n > len(w):
        skipped["bad_frame:" + p] += 1
        continue
    for k in range(n):
        cw = w[3 + 11 * k:3 + 11 * (k + 1)]
        name = ops.get(cw[0])
        if name is None:
            continue
        fpscr_in = cw[1] if whole else cw[1] & 3
        b = (cw[4] << 32) | cw[5]
        res = (cw[8] << 32) | cw[9]
        frt_in = 0x1234567811223344 if p == "ppu_fp_enabled_results" else None
        judge(p, "case%d" % k, name, 0, b, fpscr_in, frt_in, res, cw[10], 0, None)

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-44s %d" % (k, cls[f][k]))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
