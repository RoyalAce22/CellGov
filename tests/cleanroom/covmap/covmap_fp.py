"""Per-class coverage map of the scalar floating-point arithmetic forms
(fadd, fsub, fmul, fdiv, fsqrt, fres, frsqrte, fsel, the multiply-add
forms, their single forms and their record forms) in committed PPU
sweeps, read from their console captures.

Every single-word case of the tables named on the command line whose word
is one of these forms is decoded from the word itself. For each one the
decoder recomputes the result, the FPSCR and CR from the inputs with exact
IEEE semantics (Fraction arithmetic, the FPSCR's rounding mode, sticky
exception bits, FX on a new exception, the VX and FEX summaries, FPRF,
FR and FI, the VE/OE/UE/ZE/XE enable effects) and compares them with the
console's run 0, and run 0 with run 1. The record forms' CR1 is checked
against FPSCR bits 0-3 after the instruction; every other CR field must
not change.

fres and frsqrte are estimates. Their result is checked for the console's
own consistency instead: the specials exactly, a finite result inside the
architected relative-error bound (1/256 for fres, 1/32 for frsqrte), a
single-representable fres result, FPRF matching the result, and the
exception bits matching the operand class. Their FR and FI are only
tallied.

Usage: python covmap_fp.py <table> [<table> ...]   (names under tests/micro/ppu/)
       add -v to print the first mismatches of each form.
       covmap_fp.py --original|--diff|--emit <src> runs the operand-level
       modes of opdiff.py, family fparith."""
import struct, sys, collections
from fractions import Fraction

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family fparith.
    import opdiff
    opdiff.main(["fparith"] + sys.argv[1:])
    sys.exit(0)
M64 = (1 << 64) - 1

# FPSCR bit masks (bit 0 is the most significant of the low word).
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

# (precision bits, emin, emax, exponent bias adjustment for OE/UE=1)
DBL = (53, -1022, 1023, 1536)
SGL = (24, -126, 127, 192)

# A-form extended opcodes, (w >> 1) & 0x1f, by primary opcode.
A63 = {18: "fdiv", 20: "fsub", 21: "fadd", 22: "fsqrt", 23: "fsel",
       25: "fmul", 26: "frsqrte", 28: "fmsub", 29: "fmadd", 30: "fnmsub",
       31: "fnmadd"}
A59 = {18: "fdivs", 20: "fsubs", 21: "fadds", 22: "fsqrts", 24: "fres",
       25: "fmuls", 28: "fmsubs", 29: "fmadds", 30: "fnmsubs", 31: "fnmadds"}


def bits_of(f):
    return struct.unpack(">Q", struct.pack(">d", f))[0]


def decode_word(w):
    """(name, rc, frt, fra, frb, frc) or None."""
    p = w >> 26
    xo = (w >> 1) & 0x1F
    name = (A63 if p == 63 else A59 if p == 59 else {}).get(xo)
    if name is None:
        return None
    return name, w & 1, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31


class V:
    """A decoded double: kind in nan/inf/zero/fin; neg; q (Fraction, fin only)."""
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
            e = (self.bits >> 52) & 0x7FF
            return s + ("den" if e == 0 else "norm")
        return s + self.kind


def val_class(bits):
    v = V(bits)
    c = v.cls()
    if c in ("snan", "qnan"):
        return "qnan" if c == "qnan" else c
    return c


def ilog2(q):
    """floor(log2(q)) for a Fraction q > 0."""
    e = q.numerator.bit_length() - q.denominator.bit_length()
    if Fraction(2) ** e > q:
        e -= 1
    elif Fraction(2) ** (e + 1) <= q:
        e += 1
    return e


def pack(neg, q, fmt):
    """Bits of the double holding sign and magnitude q (q exactly
    representable in fmt's precision; q may be 0)."""
    if q == 0:
        return (1 << 63) if neg else 0
    f = float(q)  # q is exactly representable as a double here
    b = bits_of(f)
    return b | (1 << 63) if neg else b


def round_q(neg, q, fmt, rn, unbounded=False):
    """Round magnitude q > 0 (Fraction) to fmt in mode rn.

    Returns dict: mag (Fraction rounded, maybe inf as None), inexact,
    incremented, tiny (before rounding), overflow."""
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
        elif rn == 1:
            up = False
        elif rn == 2:
            up = not neg
        else:
            up = neg
    m = n + (1 if up else 0)
    mag = Fraction(m) * (Fraction(2) ** qe)
    overflow = (not unbounded) and mag >= Fraction(2) ** (emax + 1)
    return {"mag": mag, "inexact": rem != 0, "inc": up, "tiny": tiny,
            "overflow": overflow}


def max_finite(fmt):
    p, emin, emax, _ = fmt
    return (Fraction(2) ** (p) - 1) * Fraction(2) ** (emax - p + 1)


def fprf_of(bits, fmt):
    v = V(bits)
    c = v.cls()
    if c == "snan":
        c = "qnan"
    if c in ("+norm", "-norm", "+den", "-den") and fmt is SGL:
        # A single result is a denormal when below the single normal range.
        if abs(v.q) < Fraction(2) ** -126:
            c = c[0] + "den"
        else:
            c = c[0] + "norm"
    return FPRF[c]


def quiet(bits, single):
    b = bits | (1 << 51)
    if single:
        b &= ~((1 << 29) - 1)
    return b


DEFAULT_QNAN = 0x7FF8000000000000


def arith(name, a, b, c, fpscr_in, frt_in):
    """Exact model. Returns (result bits or None if unchanged-unknown,
    fpscr, info dict) -- result None means the target keeps frt_in."""
    single = name.endswith("s") and name not in ("fres",) or name == "fres"
    single = name in ("fadds", "fsubs", "fmuls", "fdivs", "fsqrts", "fres",
                      "fmadds", "fmsubs", "fnmadds", "fnmsubs")
    fmt = SGL if single else DBL
    rn = fpscr_in & 3
    base = name.rstrip("s") if single else name
    if name == "fres":
        base = "fres"
    info = {}
    exc = 0
    res = None
    rounded = None  # dict from round_q when a finite rounding happened
    A, Bv, C = V(a), V(b), V(c)
    if base in ("fadd", "fsub"):
        ops = [A, Bv]
    elif base in ("fmul",):
        ops = [A, C]
    elif base in ("fdiv",):
        ops = [A, Bv]
    elif base in ("fsqrt", "frsqrte", "fres"):
        ops = [Bv]
    else:
        ops = [A, Bv, C]  # madd forms: NaN priority A, B, C
    if any(o.snan for o in ops):
        exc |= VXSNAN
    nan = next((o for o in ops if o.kind == "nan"), None)
    neg_result = base in ("fnmadd", "fnmsub")

    def sgn(v):
        return -1 if v.neg else 1

    val = None   # exact Fraction result (nonzero) or ("inf", neg) / ("zero", neg)
    if nan is not None and base in ("fmadd", "fmsub", "fnmadd", "fnmsub")             and A.kind != "nan" and C.kind != "nan"             and {A.kind, C.kind} == {"inf", "zero"}:
        # The console raises VXIMZ for 0 x inf even when the addend is a NaN.
        exc |= VXIMZ
        info["vximz_with_nan_addend"] = True
    if nan is not None:
        res = quiet(nan.bits, single)
        info["nan_from"] = "ABC"[[A, Bv, C].index(nan)] if nan in (A, Bv, C) else "?"
        # Invalid-operation conditions that a QNaN operand does not mask
        # are not raised: a NaN operand gives the NaN result alone.
    elif base in ("fadd", "fsub"):
        x, y = A, Bv
        ysign = y.neg ^ (base == "fsub")
        if x.kind == "inf" and y.kind == "inf":
            if x.neg != ysign:
                exc |= VXISI
            else:
                val = ("inf", x.neg)
        elif x.kind == "inf":
            val = ("inf", x.neg)
        elif y.kind == "inf":
            val = ("inf", ysign)
        else:
            xq = x.q if x.kind == "fin" else Fraction(0)
            yq = (y.q if y.kind == "fin" else Fraction(0)) * (-1 if base == "fsub" else 1)
            s = xq + yq
            if s == 0:
                if x.kind == "zero" and y.kind == "zero" and x.neg == ysign:
                    val = ("zero", x.neg)
                else:
                    val = ("zero", rn == 3)
            else:
                val = s
    elif base == "fmul":
        x, y = A, C
        if (x.kind == "inf" and y.kind == "zero") or (x.kind == "zero" and y.kind == "inf"):
            exc |= VXIMZ
        elif x.kind == "inf" or y.kind == "inf":
            val = ("inf", x.neg ^ y.neg)
        elif x.kind == "zero" or y.kind == "zero":
            val = ("zero", x.neg ^ y.neg)
        else:
            val = x.q * y.q
    elif base == "fdiv":
        x, y = A, Bv
        if x.kind == "inf" and y.kind == "inf":
            exc |= VXIDI
        elif x.kind == "zero" and y.kind == "zero":
            exc |= VXZDZ
        elif y.kind == "zero" and x.kind == "fin":
            exc |= ZX
            val = ("inf", x.neg ^ y.neg)
            info["zx"] = True
        elif x.kind == "inf":
            val = ("inf", x.neg ^ y.neg)
        elif y.kind == "zero" or y.kind == "inf" or x.kind == "zero":
            val = ("zero", x.neg ^ y.neg)
        else:
            val = x.q / y.q
    elif base == "fsqrt":
        x = Bv
        if x.kind == "zero":
            val = ("zero", x.neg)
        elif x.neg:
            exc |= VXSQRT
        elif x.kind == "inf":
            val = ("inf", False)
        else:
            val = ("sqrt", x.q)
    elif base in ("fmadd", "fmsub", "fnmadd", "fnmsub"):
        x, y, z = A, C, Bv
        zsign = z.neg ^ (base in ("fmsub", "fnmsub"))
        pinf = x.kind == "inf" or y.kind == "inf"
        pzero = x.kind == "zero" or y.kind == "zero"
        if pinf and pzero:
            exc |= VXIMZ
        elif pinf:
            pneg = x.neg ^ y.neg
            if z.kind == "inf" and zsign != pneg:
                exc |= VXISI
            else:
                val = ("inf", pneg)
        elif z.kind == "inf":
            val = ("inf", zsign)
        else:
            pq = Fraction(0) if pzero else x.q * y.q
            zq = Fraction(0) if z.kind == "zero" else z.q * (-1 if base in ("fmsub", "fnmsub") else 1)
            s = pq + zq
            if s == 0:
                pneg = x.neg ^ y.neg
                if pzero and z.kind == "zero" and pneg == zsign:
                    val = ("zero", pneg)
                else:
                    val = ("zero", rn == 3)
            else:
                val = s
    elif base == "fsel":
        return None, None, {"fsel": True}
    else:
        val = ("estimate",)

    invalid = bool(exc & (VX_ALL & ~VXSNAN)) or (exc & VXSNAN)
    if exc & VX_ALL and nan is None:
        res = DEFAULT_QNAN
    fr = fi = False
    ve_blocked = bool(exc & VX_ALL) and (fpscr_in & VE)
    ze_blocked = bool(exc & ZX) and (fpscr_in & ZE)
    if res is None and val is not None:
        if isinstance(val, tuple) and val[0] == "inf":
            res = 0xFFF0000000000000 if val[1] else 0x7FF0000000000000
        elif isinstance(val, tuple) and val[0] == "zero":
            res = (1 << 63) if val[1] else 0
        else:
            if isinstance(val, tuple) and val[0] == "sqrt":
                # correctly rounded sqrt via a 128-bit floor plus a sticky half unit
                q = val[1]
                e = ilog2(q)
                k = 130 - e // 2
                sc = q * (Fraction(2) ** (2 * k))
                fl = sc.numerator // sc.denominator
                import math
                m = math.isqrt(fl)
                exact = m * m == sc
                mag = Fraction(2 * m + (0 if exact else 1)) / (Fraction(2) ** (k + 1))
                neg = False
            else:
                neg = val < 0
                mag = -val if neg else val
            # The negated forms round the sum, then negate it.
            rneg = neg
            r = round_q(rneg, mag, fmt, rn)
            rounded = r
            info["tiny"] = r["tiny"]
            if r["overflow"]:
                exc |= OX
                if fpscr_in & OE:
                    r2 = round_q(rneg, mag / (Fraction(2) ** fmt[3]), fmt, rn, unbounded=True)
                    res = pack(rneg, r2["mag"], fmt)
                    fr, fi = r2["inc"], r2["inexact"]
                    if r2["inexact"]:
                        exc |= XX
                else:
                    exc |= XX
                    fi = True
                    away = rn == 0 or (rn == 2 and not rneg) or (rn == 3 and rneg)
                    # The console sets FR on every disabled overflow, the
                    # rounding to the largest finite number included.
                    fr = True
                    if away:
                        res = 0xFFF0000000000000 if rneg else 0x7FF0000000000000
                    else:
                        res = pack(rneg, max_finite(fmt), fmt)
                    info["overflow"] = True
            elif r["tiny"] and (fpscr_in & UE):
                exc |= UX
                r2 = round_q(rneg, mag * (Fraction(2) ** fmt[3]), fmt, rn, unbounded=True)
                res = pack(rneg, r2["mag"], fmt)
                fr, fi = r2["inc"], r2["inexact"]
                if r2["inexact"]:
                    exc |= XX
            else:
                if r["tiny"] and r["inexact"]:
                    exc |= UX
                if r["inexact"]:
                    exc |= XX
                fr, fi = r["inc"], r["inexact"]
                res = pack(rneg, r["mag"], fmt)
    if neg_result and res is not None and V(res).kind != "nan":
        res ^= 1 << 63
    # FPSCR
    fpscr = fpscr_in & ~(FR | FI)
    new = exc & ~fpscr_in & EXC
    fpscr |= exc
    if new:
        fpscr |= FX
    if ve_blocked or ze_blocked:
        out = None  # target unchanged; FPRF unchanged; FR FI cleared
    else:
        out = res
        fpscr &= ~FPRF_MASK
        fpscr |= fprf_of(res, fmt) << 12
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
    fpscr = (fpscr & ~FEX) | (FEX if fex else 0)
    info["exc"] = exc
    info["blocked"] = bool(ve_blocked or ze_blocked)
    return out, fpscr, info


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


def estimate_check(name, b, res, fpscr, fpscr_in, c, tag):
    """Consistency checks for fres / frsqrte. Returns list of failures."""
    fails = []
    x = V(b)
    r = V(res)
    single = name == "fres"
    exp_exc = 0
    blocked = (x.kind == "zero" and fpscr_in & ZE) or \
        (name == "frsqrte" and x.neg and x.kind != "nan" and x.kind != "zero" and fpscr_in & VE) or \
        (x.snan and fpscr_in & VE)
    if blocked:
        c[tag + "target_unchanged_(enabled_exception)"] += 1
        return []
    if fpscr_in & UE and x.kind == "fin" and name == "fres" and abs(1 / x.q) < Fraction(2) ** -126:
        c[tag + "fres_ue_scaled_result"] += 1
        return [] if fpscr & UX else ["fres_ue_no_ux"]
    if x.kind == "nan":
        if res != quiet(b, single):
            fails.append("nan_result")
        if x.snan:
            exp_exc |= VXSNAN
        cls_ = "nan"
    elif x.kind == "zero":
        if res != (0xFFF0000000000000 if x.neg else 0x7FF0000000000000):
            fails.append("zero_result")
        exp_exc |= ZX
        cls_ = "zero"
    elif x.kind == "inf":
        if name == "frsqrte" and x.neg:
            if res != DEFAULT_QNAN:
                fails.append("neg_inf_result")
            exp_exc |= VXSQRT
        elif res != ((1 << 63) if x.neg else 0):
            fails.append("inf_result")
        cls_ = "inf"
    elif name == "frsqrte" and x.neg:
        if res != DEFAULT_QNAN:
            fails.append("neg_result")
        exp_exc |= VXSQRT
        cls_ = "neg"
    else:
        cls_ = "fin"
        if r.kind == "fin":
            if name == "fres":
                err = abs(r.q * x.q - 1)
                if err > Fraction(1, 256):
                    fails.append("fres_error>1/256")
                if res & ((1 << 29) - 1):
                    fails.append("fres_not_single")
            else:
                err = abs(r.q * r.q * x.q - 1)
                if err > Fraction(2, 32) + Fraction(1, 1024):
                    fails.append("frsqrte_error>1/32")
        else:
            # Reciprocal out of the single range: overflow to inf or underflow to 0.
            if name == "fres":
                if r.kind == "inf":
                    exp_exc |= OX | XX
                    c[tag + "fres_overflow_to_inf"] += 1
                elif r.kind == "zero":
                    exp_exc |= UX | XX
                    c[tag + "fres_underflow_to_zero"] += 1
                else:
                    fails.append("fres_nonfinite")
            else:
                fails.append("frsqrte_nonfinite")
        if name == "fres" and r.kind == "fin":
            inv = 1 / x.q
            if abs(inv) < Fraction(2) ** -126:
                # The console gives a denormal fres result with UX clear.
                c[tag + "fres_denormal_result_ux=%d" % bool(fpscr & UX & ~fpscr_in)] += 1
                exp_exc |= fpscr & UX & ~fpscr_in
            if abs(inv) >= Fraction(2) ** 128:
                fails.append("fres_finite_but_reciprocal_overflows")
    c[tag + "operand=" + cls_ + ("-" if x.neg and x.kind != "nan" else "")] += 1
    got_exc = fpscr & (EXC & ~XX)
    if got_exc & ~fpscr_in != exp_exc & ~XX & ~fpscr_in:
        fails.append("exc_bits(got %s)" % diffbits(got_exc & ~fpscr_in, exp_exc & ~XX & ~fpscr_in))
    if not (fpscr_in & (VE | ZE)) or not (exp_exc & (VX_ALL | ZX)):
        if ((fpscr >> 12) & 0x1F) != fprf_of(res, SGL if single else DBL):
            fails.append("fprf")
    if fpscr & XX and not fpscr_in & XX:
        c[tag + "xx_set"] += 1
    c[tag + "fr=%d,fi=%d" % (bool(fpscr & FR), bool(fpscr & FI))] += 1
    return fails


cls = collections.defaultdict(lambda: collections.defaultdict(int))
skipped = collections.defaultdict(int)
shown = collections.defaultdict(int)
VERBOSE = "-v" in sys.argv
for t in [a for a in sys.argv[1:] if a != "-v"]:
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
        name, rc, frt, fra, frb, frc = ds[0]
        form = name + ("." if rc else "")
        inp = parse_inputs(r[3])
        rec = r[4].split(",")
        if "f%d" % frt not in rec:
            skipped["dest_not_recorded:" + t] += 1
            continue
        if "f%d" % frt not in inp and frt not in (fra, frb, frc):
            pass
        get = lambda n: inp.get("f%d" % n, 0) & M64
        a, b, cc = get(fra), get(frb), get(frc)
        fpscr_in = inp.get("fpscr", 0) & 0xFFFFFFFF
        crin = inp.get("cr", 0) & 0xFFFFFFFF
        slot = rec.index("f%d" % frt)
        base = 24 + 128 * i
        run0, run1 = fr[base:base + 64], fr[base + 64:base + 128]
        res, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
        cr, = struct.unpack(">I", run0[40:44])
        fpscr, = struct.unpack(">I", run0[52:56])
        c = cls[form]
        c["cases"] += 1
        c["table:" + t] += 1
        if run0[:56] != run1[:56]:
            c["runs_differ!"] += 1
        if fpscr_in & NI:
            skipped["ni_mode:" + t] += 1
            continue
        c["rn=%d" % (fpscr_in & 3)] += 1
        en = [n for n, m in (("VE", VE), ("OE", OE), ("UE", UE), ("ZE", ZE), ("XE", XE)) if fpscr_in & m]
        c["enables=" + ("+".join(en) if en else "none")] += 1
        if fpscr_in & EXC:
            c["fpscr_in_sticky_preset"] += 1
        tag = ""
        ok = True
        why = []
        if name == "fsel":
            A = V(a)
            pick = cc if (A.kind != "nan" and (not A.neg or A.kind == "zero")) else b
            c["fsel_" + ("nan" if A.kind == "nan" else "A>=0" if pick == cc else "A<0")] += 1
            if A.kind == "zero" and A.neg:
                c["fsel_A=-0_picks_C"] += 1
            if res != pick:
                why.append("result")
            if fpscr != fpscr_in:
                why.append("fpscr_changed(%s)" % diffbits(fpscr, fpscr_in))
            exp_fpscr = fpscr_in
        elif name in ("fres", "frsqrte"):
            why += estimate_check(name, b, res, fpscr, fpscr_in, c, "")
            exp_fpscr = fpscr  # judged by the checks above
        elif name in ("fadds", "fsubs", "fmuls", "fdivs", "fmadds", "fmsubs",
                      "fnmadds", "fnmsubs", "fsqrts") and any(
                V(x).kind == "fin" and (abs(V(x).q) >= Fraction(2) ** 128 or abs(V(x).q) < Fraction(2) ** -149)
                for x in (a, b, cc)):
            # An operand outside the single range gives an undefined result;
            # the original only uses single-representable operands.
            c["single_operand_outside_single_range(not_judged)"] += 1
            continue
        else:
            want, exp_fpscr, info = arith(name, a, b, cc, fpscr_in, None)
            if want is None:
                frt_in = inp.get("f%d" % frt)
                if frt in (fra, frb, frc):
                    frt_in = get(frt)
                c["target_unchanged_(enabled_exception)"] += 1
                if frt_in is None:
                    c["target_unchanged_unknown_input"] += 1
                elif res != frt_in:
                    why.append("unchanged_target")
            elif res != want:
                why.append("result(got %016x want %016x)" % (res, want))
            if fpscr != exp_fpscr:
                why.append("fpscr(diff %s)" % diffbits(fpscr, exp_fpscr))
            exc = info.get("exc", 0)
            for nm, m in (("VXSNAN", VXSNAN), ("VXISI", VXISI), ("VXIDI", VXIDI),
                          ("VXZDZ", VXZDZ), ("VXIMZ", VXIMZ), ("VXSQRT", VXSQRT),
                          ("ZX", ZX), ("OX", OX), ("UX", UX), ("XX", XX)):
                if exc & m:
                    c["raises_" + nm] += 1
            if not exc:
                c["exact_no_exception"] += 1
            if info.get("tiny") and not exc & UX:
                c["tiny_exact"] += 1
            if "nan_from" in info:
                c["qnan_propagated_from_" + info["nan_from"]] += 1
            if exc & VX_ALL and "nan_from" not in info:
                c["default_qnan"] += 1
            if want is not None:
                rc_ = val_class(want)
                c["result=" + rc_] += 1
            if exp_fpscr & FR:
                c["FR=1"] += 1
            # operand classes
            for lab, n in (("A", fra), ("B", frb), ("C", frc)):
                used = {"fadd": "AB", "fsub": "AB", "fmul": "AC", "fdiv": "AB",
                        "fsqrt": "B"}.get(name.rstrip("s") if name not in ("fsel",) else name, "ABC")
                if lab in used:
                    c["op%s=%s" % (lab, val_class(get(n)))] += 1
            single = name in ("fadds", "fsubs", "fmuls", "fdivs", "fsqrts",
                              "fmadds", "fmsubs", "fnmadds", "fnmsubs")
            if single and want is not None and V(want).kind != "nan":
                # Single result classes that a double result would not show.
                dname = name[:-1] if name != "fsqrts" else "fsqrt"
                dwant, dfp, dinfo = arith(dname, a, b, cc, fpscr_in & ~(VE | OE | UE | ZE | XE), None)
                if dwant is not None and V(dwant).kind == "fin" and V(want).kind == "inf":
                    c["single_overflow_double_finite"] += 1
                if dwant is not None and V(dwant).kind == "fin" and V(want).kind in ("zero", "fin") \
                        and abs(V(dwant).q) < Fraction(2) ** -126:
                    c["single_tiny_double_normal_or_den"] += 1
                if dwant != want and V(dwant).kind == "fin" and V(want).kind == "fin":
                    c["single_rounding_differs_from_double"] += 1
        # CR
        if rc:
            exp_cr = (crin & ~0x0F000000) | (((fpscr >> 28) & 0xF) << 24)
            cr1 = (fpscr >> 28) & 0xF
            names = [n for n, m in (("FX", 8), ("FEX", 4), ("VX", 2), ("OX", 1)) if cr1 & m]
            c["cr1=" + ("+".join(names) if names else "0")] += 1
            if cr != exp_cr:
                why.append("cr(got %08x want %08x)" % (cr, exp_cr))
            if crin & 0x0F000000:
                c["cr1_preset_overwritten"] += 1
        elif cr != crin:
            why.append("cr_changed_no_rc")
        if why:
            key = why[0].split("(")[0]
            c["MISMATCH!:" + key] += 1
            if VERBOSE and shown[form] < 6:
                shown[form] += 1
                print("  %s %s row %d %s fpscr_in=%08x a=%016x b=%016x c=%016x res=%016x fpscr=%08x exp=%08x: %s"
                      % (form, t, i, r[0], fpscr_in, a, b, cc, res, fpscr, exp_fpscr, "; ".join(why)))

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-42s %d" % (k, cls[f][k]))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
