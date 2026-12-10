"""The floating-point families of opdiff.py: arithmetic, compare,
conversion, load and store.

opdiff.py runs them as it runs its own families:

  opdiff.py <family> --original|--diff|--emit <src>

<family> is fparith, fpcmp, fpconv, fpload or fpstore.

A tuple of an arithmetic, compare or conversion form is (form, the
source FPR values as double bit patterns, parameters, read state):

- the operands of an A-form are named by field: fa, fc, fb, in the
  order of the assembler operands;
- a compare's parameter is its BF;
- the read state is the FPSCR, which supplies the rounding mode and the
  enable bits; the original clears it before each instruction.

A single-precision original holds its operand in a float variable, so
the FPR holds the float as a double; the tuple holds that double.

The original's preset is CR and FPSCR clear, and it observes the target
FPR, the FPSCR and the whole CR (a compare has no target FPR). The
driver of a committed case stores CR at +40 and the mffs result at +48
of each run, so a case observes both; it holds a tuple when CR and FPSCR
are clear before the words and the two runs agree on the target FPR, CR
and the FPSCR word.

A tuple of a load or store is (form, the datum, the address parameters,
the effective address modulo 8):

- the datum of a load is the bytes at the effective address; of a
  store, the FRS value;
- the address parameters are the displacement d of a D-form, or for an
  X-form the RB value when RA holds the base, or `ra=0` when RA holds 0
  and RB the base;
- the original's array is word-aligned on its stack, and its doubleword
  alignment is the compiler's choice, so each access counts at both
  values of the effective address modulo 8 that the array allows;
- a store's tuple also names `at`, the effective address's offset in the
  original's 12-byte array, which the original clears before the store
  and reads back whole.

A load reads no CR, XER or FPSCR state, and the original observes the
target FPR and, for an update form, RA less the base. A committed case
holds a load tuple when it records the target FPR and, for an update
form, RA after the postlude subf rA, r10, rA. A store's preset is its
12-byte array clear; a committed case holds a store tuple when those 12
bytes are clear in its buffer, its records cover them, and it records
RA as a load does.

The script uses only the standard library and is ASCII."""
import re
import struct

import opdiff
from opdiff import Tup, M64, slot_bytes, c_int


def runs_agree_fp(case, regs):
    """Both runs agree on XER, CR, the FPSCR word and each of `regs`."""
    if case.run0[32:44] != case.run1[32:44] or case.run0[52:56] != case.run1[52:56]:
        return False
    for r in regs:
        b = slot_bytes(case, r)
        if b is None or b[0] != b[1]:
            return False
    return True


# ---------------------------------------------------------------- values

def f2d(x):
    """The double bit pattern of the float nearest `x`."""
    f = struct.unpack(">f", struct.pack(">f", x))[0]
    return struct.unpack(">Q", struct.pack(">d", f))[0]


def d2d(x):
    return struct.unpack(">Q", struct.pack(">d", x))[0]


NAMED = {"NAN": float("nan"), "INFINITY": float("inf"),
         "FLT_MIN": 2.0 ** -126, "FLT_MAX": float.fromhex("0x1.fffffep+127"),
         "DBL_MIN": 2.0 ** -1022, "DBL_MAX": float.fromhex("0x1.fffffffffffffp+1023")}


def c_float(tok):
    tok = tok.strip()
    neg = tok.startswith("-")
    body = tok[1:] if neg else tok
    if body in NAMED:
        v = NAMED[body]
    else:
        v = float(body.rstrip("fF"))
    return -v if neg else v


def fp_table(src, name, single):
    """The original's operand array `name`, as double bit patterns. A NaN
    is the quiet NaN with no payload that C's NAN gives."""
    m = re.search(r"\b" + name + r"\[\]\s*=\s*\{(.*?)\};", src, re.S)
    if not m:
        raise SystemExit("no %s table in the original" % name)
    body = re.sub(r"//[^\n]*", "", m.group(1))
    out = []
    for tok in body.split(","):
        if not tok.strip():
            continue
        v = c_float(tok)
        if v != v:
            out.append(0x7FF8000000000000)
        else:
            out.append(f2d(v) if single else d2d(v))
    return out


def tables(src):
    return {"F": fp_table(src, "testFloats", True), "D": fp_table(src, "testDoubles", False)}


# ---------------------------------------------------------------- arith

A63 = {18: "fdiv", 20: "fsub", 21: "fadd", 22: "fsqrt", 23: "fsel", 25: "fmul",
       26: "frsqrte", 28: "fmsub", 29: "fmadd", 30: "fnmsub", 31: "fnmadd"}
A59 = {18: "fdivs", 20: "fsubs", 21: "fadds", 22: "fsqrts", 24: "fres", 25: "fmuls",
       28: "fmsubs", 29: "fmadds", 30: "fnmsubs", 31: "fnmadds"}
A_BY_NAME = {v: (63, k) for k, v in A63.items()}
A_BY_NAME.update({v: (59, k) for k, v in A59.items()})


def a_fields(base):
    """The FPR fields an A-form reads, in assembler order."""
    if base in ("fsqrt", "fsqrts", "fres", "frsqrte"):
        return ("fb",)
    if base in ("fmul", "fmuls"):
        return ("fa", "fc")
    if base.startswith(("fadd", "fsub", "fdiv")):
        return ("fa", "fb")
    return ("fa", "fc", "fb")


FIELD_SHIFT = {"fa": 16, "fb": 11, "fc": 6}


class FpBase:
    vec = False
    preset = "CR=0, FPSCR=0"
    preset_text = "CR and FPSCR clear"

    def fp_state(self, case):
        return (("fpscr", case.inputs.get("fpscr", 0) & 0xFFFFFFFF),)

    def same(self, case):
        return case.cr() == 0


class FpArith(FpBase):
    name = "fparith"
    observe = "the target FPR, the FPSCR and the whole CR"
    probe = "ppu_fp_arith_edge_cross"
    about = "the scalar floating-point arithmetic and multiply-add instructions"
    detail = ("Each two-source form crosses every value of a 20-value edge set with "
              "every other; each one-source form takes each value; each three-source "
              "form takes each pair, with its third operand the set's value at the "
              "sum of the pair's indices. A single form's set holds floats.")
    observe_text = "f4, XER, CR and the FPSCR"
    layout = ("Each run holds f4 at +0, XER at +32, CR at +40 and the mffs result "
              "at +48.")

    def original(self, src):
        t = tables(src)
        out = []
        pat = re.compile(r'ITERATE([123])([FD])\(__asm__\s*\("([a-z.]+)\s+%0,[^"]*"')
        for n, kind, form in pat.findall(src):
            vals = t[kind]
            fields = a_fields(form.rstrip("."))
            if len(fields) != int(n):
                raise SystemExit("unread original line: %s" % form)
            st = (("fpscr", 0),)
            k = len(vals)
            for i in range(k):
                if n == "1":
                    out.append(Tup(form, ((fields[0], vals[i]),), (), st))
                    continue
                for j in range(k):
                    v = [vals[i], vals[j], vals[(i + j) % k]][:int(n)]
                    out.append(Tup(form, tuple(zip(fields, v)), (), st))
        return out

    def decode(self, w):
        po = w >> 26
        table = A63 if po == 63 else A59 if po == 59 else None
        if table is None:
            return None
        f = table.get((w >> 1) & 0x1F)
        if f is None:
            return None
        fields = a_fields(f)
        for fld, sh in FIELD_SHIFT.items():
            if fld not in fields and (w >> sh) & 31:
                return None
        regs = tuple((fld, (w >> FIELD_SHIFT[fld]) & 31) for fld in fields)
        return f + ("." if w & 1 else ""), (w >> 21) & 31, regs

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None:
            return None
        form, frt, regs = d
        dest = "f%d" % frt
        if dest not in case.record or not runs_agree_fp(case, [dest]):
            return None
        ops = tuple((k, case.inputs.get("f%d" % r, 0) & M64) for k, r in regs)
        return [(Tup(form, ops, (), self.fp_state(case)), self.same(case))]

    def emit(self, t):
        base = t.form.rstrip(".")
        po, xo = A_BY_NAME[base]
        w = (po << 26) | (4 << 21) | (xo << 1) | (1 if t.form.endswith(".") else 0)
        ins = ["cr=0x0", "xer=0x0", "fpscr=0x%x" % dict(t.state)["fpscr"]]
        names = []
        for n, (fld, v) in enumerate(t.ops, 1):
            w |= n << FIELD_SHIFT[fld]
            ins.append("f%d=0x%016x" % (n, v))
            names.append("f%d" % n)
        asm = "%s f4, %s" % (t.form, ", ".join(names))
        return w, asm, ins, "f4"


# ---------------------------------------------------------------- compare

class FpCmp(FpBase):
    name = "fpcmp"
    observe = "the FPSCR and the whole CR"
    probe = "ppu_fp_compare_edge_cross"
    about = "the scalar floating-point compare instructions"
    detail = ("Each form crosses every value of a 20-value edge set with every other, "
              "once over doubles and once over floats, into CR field 1.")
    observe_text = "XER, CR and the FPSCR"
    layout = "Each run holds XER at +32, CR at +40 and the mffs result at +48."

    def original(self, src):
        t = tables(src)
        out = []
        pat = re.compile(r'ITERATE2([FD])\(__asm__\s*\("(fcmp[uo])\s+(\d),%1,%2')
        for kind, form, bf in pat.findall(src):
            vals = t[kind]
            for a in vals:
                for b in vals:
                    out.append(Tup(form, (("fa", a), ("fb", b)), (("bf", int(bf)),),
                                   (("fpscr", 0),)))
        return out

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        w = case.words[0]
        if w >> 26 != 63 or w & 1 or (w >> 21) & 3:
            return None
        xo = (w >> 1) & 0x3FF
        if xo not in (0, 32) or not runs_agree_fp(case, []):
            return None
        form = "fcmpu" if xo == 0 else "fcmpo"
        g = lambda r: case.inputs.get("f%d" % r, 0) & M64
        ops = (("fa", g((w >> 16) & 31)), ("fb", g((w >> 11) & 31)))
        return [(Tup(form, ops, (("bf", (w >> 23) & 7),), self.fp_state(case)),
                 self.same(case))]

    def emit(self, t):
        bf = dict(t.params)["bf"]
        xo = 0 if t.form == "fcmpu" else 32
        w = (63 << 26) | (bf << 23) | (1 << 16) | (2 << 11) | (xo << 1)
        o = dict(t.ops)
        ins = ["cr=0x0", "xer=0x0", "fpscr=0x%x" % dict(t.state)["fpscr"],
               "f1=0x%016x" % o["fa"], "f2=0x%016x" % o["fb"]]
        return w, "%s cr%d, f1, f2" % (t.form, bf), ins, "-"


# ---------------------------------------------------------------- conversion

XO_CONV = {"frsp": 12, "fctiw": 14, "fctiwz": 15, "fctid": 814, "fctidz": 815,
           "fcfid": 846}
XO_CONV_BY_CODE = {v: k for k, v in XO_CONV.items()}


class FpConv(FpBase):
    name = "fpconv"
    observe = "the target FPR, the FPSCR and the whole CR"
    probe = "ppu_fp_convert_edge_cross"
    about = "the scalar floating-point rounding and conversion instructions"
    detail = ("Each form takes each value of a 20-value edge set, once as a double "
              "and once as a float held as a double.")
    observe_text = "f4, XER, CR and the FPSCR"
    layout = ("Each run holds f4 at +0, XER at +32, CR at +40 and the mffs result "
              "at +48.")

    def original(self, src):
        t = tables(src)
        out = []
        pat = re.compile(r'ITERATE1([FD])\(__asm__\s*\("([a-z.]+)\s+%0,%1"')
        for kind, form in pat.findall(src):
            if form.rstrip(".") not in XO_CONV:
                raise SystemExit("unread original line: %s" % form)
            for v in t[kind]:
                out.append(Tup(form, (("fb", v),), (), (("fpscr", 0),)))
        return out

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        w = case.words[0]
        if w >> 26 != 63 or (w >> 16) & 31:
            return None
        f = XO_CONV_BY_CODE.get((w >> 1) & 0x3FF)
        if f is None:
            return None
        form = f + ("." if w & 1 else "")
        dest = "f%d" % ((w >> 21) & 31)
        if dest not in case.record or not runs_agree_fp(case, [dest]):
            return None
        ops = (("fb", case.inputs.get("f%d" % ((w >> 11) & 31), 0) & M64),)
        return [(Tup(form, ops, (), self.fp_state(case)), self.same(case))]

    def emit(self, t):
        base = t.form.rstrip(".")
        w = ((63 << 26) | (4 << 21) | (1 << 11) | (XO_CONV[base] << 1)
             | (1 if t.form.endswith(".") else 0))
        ins = ["cr=0x0", "xer=0x0", "fpscr=0x%x" % dict(t.state)["fpscr"],
               "f1=0x%016x" % t.ops[0][1]]
        return w, "%s f4, f1" % t.form, ins, "f4"


# ---------------------------------------------------------------- memory

D_LOAD = {48: "lfs", 49: "lfsu", 50: "lfd", 51: "lfdu"}
X_LOAD = {535: "lfsx", 567: "lfsux", 599: "lfdx", 631: "lfdux"}
D_STORE = {52: "stfs", 53: "stfsu", 54: "stfd", 55: "stfdu"}
X_STORE = {663: "stfsx", 695: "stfsux", 727: "stfdx", 759: "stfdux", 983: "stfiwx"}
MEM_BY_NAME = {v: ("d", k) for k, v in list(D_LOAD.items()) + list(D_STORE.items())}
MEM_BY_NAME.update({v: ("x", k) for k, v in list(X_LOAD.items()) + list(X_STORE.items())})
ADDI = 14
SUBF_XO = 40
V_BYTES = 12  # the original's array: three words
EA_AT = 64  # where an emitted case puts its effective address in the buffer


def size_of(form):
    return 4 if form.startswith(("lfs", "stfs", "stfi")) else 8


def sx16(v):
    return v - 0x10000 if v & 0x8000 else v


def mem_bytes(case):
    text = case.inputs.get("mem")
    if not isinstance(text, str):
        return None
    b = bytes.fromhex(text[2:].replace("_", ""))
    return b + bytes(256 - len(b))


def addr_expr(e):
    """The offset in the array of `&v[k]`, or None for a plain integer."""
    m = re.fullmatch(r"\s*&v\[(\d+)\]\s*", e)
    return 4 * int(m.group(1)) if m else None


class FpMem:
    vec = False
    preset_text = "CR, XER and the FPSCR clear"
    layout = ("Each run holds the records in order from +0, XER at +32, CR at +40 "
              "and the mffs result at +48.")

    def parse(self, src, macro):
        """Each access of the original: (form, update, x-form, base offset
        in the array, d, rb, ra0)."""
        out = []
        pat = re.compile(macro + r'([1-4])\("([a-z]+)\s+0,\s*([^"]*)",\s*([^;]*)\);')
        for kind, form, rest, args in pat.findall(src):
            args = [a.strip() for a in args.rstrip(") ").split(",")]
            if kind in "12":
                m = re.fullmatch(r"(-?\d+)\(11\)", rest.replace(" ", ""))
                base = addr_expr(args[0])
                if not m or base is None:
                    raise SystemExit("unread original line: %s %s" % (form, rest))
                out.append((form, base, ("d", int(m.group(1)))))
            else:
                if rest.replace(" ", "") != "11,12":
                    raise SystemExit("unread original line: %s %s" % (form, rest))
                ra, rb = args[0], args[1]
                if addr_expr(ra) is not None:
                    out.append((form, addr_expr(ra), ("rb", c_int(rb))))
                elif c_int(ra) == 0 and addr_expr(rb) is not None:
                    out.append((form, addr_expr(rb), ("ra", 0)))
                else:
                    raise SystemExit("unread original line: %s %s" % (form, args))
        return out

    @staticmethod
    def ea_in_v(base, param):
        k, v = param
        return base + (v if k in ("d", "rb") else 0)

    def decode_case(self, case):
        """(form, frt, ra, address params, EA in the buffer, RA recorded as
        EA less the buffer) or None."""
        words = list(case.words)
        sym = {10: 0}  # registers holding the buffer plus an offset
        post = None
        if words and words[0] >> 26 == ADDI and (words[0] >> 16) & 31 == 10:
            sym[(words[0] >> 21) & 31] = sx16(words[0] & 0xFFFF)
            words = words[1:]
        if len(words) == 2:
            w = words[1]
            if (w >> 26 == 31 and (w >> 1) & 0x1FF == SUBF_XO and (w >> 16) & 31 == 10
                    and (w >> 21) & 31 == (w >> 11) & 31):
                post = (w >> 21) & 31
            else:
                return None
        if len(words) != 1 and post is None:
            return None
        w = words[0]
        po = w >> 26
        frt, ra, rb = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        if po in D_LOAD or po in D_STORE:
            form = D_LOAD.get(po) or D_STORE.get(po)
            if ra not in sym:
                return None
            d = sx16(w & 0xFFFF)
            param, ea = ("d", d), sym[ra] + d
        elif po == 31 and (((w >> 1) & 0x3FF) in X_LOAD or ((w >> 1) & 0x3FF) in X_STORE):
            xo = (w >> 1) & 0x3FF
            form = X_LOAD.get(xo) or X_STORE.get(xo)
            if ra in sym and rb not in sym:
                n = case.inputs.get("r%d" % rb, 0) & M64
                n = n - (1 << 64) if n >> 63 else n
                param, ea = ("rb", n), sym[ra] + n
            elif ra and ra not in sym and rb in sym and case.inputs.get("r%d" % ra) == 0:
                param, ea = ("ra", 0), sym[rb]
            else:
                return None
        else:
            return None
        if "u" in form[3:]:
            if post != ra:
                return None
        elif post is not None:
            return None
        if not 0 <= ea <= 256 - size_of(form):
            return None
        return form, frt, ra, param, ea

    def emit_addr(self, t):
        """The prelude, the base and index registers and the inputs that put
        the tuple's effective address at EA_AT plus its alignment."""
        p = dict(t.params)
        ea = EA_AT + p["ea8"]
        kind = "d" if "d" in p else "x"
        if kind == "d":
            pre = (ADDI << 26) | (4 << 21) | (10 << 16) | ((ea - p["d"]) & 0xFFFF)
            return [pre], "addi r4, r10, %d" % (ea - p["d"]), [], (4, None, p["d"])
        if "rb" in p:
            pre = (ADDI << 26) | (4 << 21) | (10 << 16) | ((ea - p["rb"]) & 0xFFFF)
            return ([pre], "addi r4, r10, %d" % (ea - p["rb"]),
                    ["r5=0x%x" % (p["rb"] & M64)], (4, 5, None))
        pre = (ADDI << 26) | (5 << 21) | (10 << 16) | ea
        return [pre], "addi r5, r10, %d" % ea, ["r4=0x0"], (4, 5, None)

    def emit_op(self, t, fr, regs):
        ra, rb, d = regs
        kind, code = MEM_BY_NAME[t.form]
        if kind == "d":
            w = (code << 26) | (fr << 21) | (ra << 16) | (d & 0xFFFF)
            asm = "%s f%d, %d(r%d)" % (t.form, fr, d, ra)
        else:
            w = (31 << 26) | (fr << 21) | (ra << 16) | (rb << 11) | (code << 1)
            asm = "%s f%d, r%d, r%d" % (t.form, fr, ra, rb)
        return w, asm

    def emit_words(self, t, fr):
        pre, pre_asm, ins, regs = self.emit_addr(t)
        w, asm = self.emit_op(t, fr, regs)
        words, texts = pre + [w], [pre_asm, asm]
        if "u" in t.form[3:]:
            words.append((31 << 26) | (4 << 21) | (10 << 16) | (4 << 11) | (SUBF_XO << 1))
            texts.append("subf r4, r10, r4")
        return words, "; ".join(texts), ins


class FpLoad(FpMem):
    name = "fpload"
    preset = "none read (a load reads no CR, XER or FPSCR state)"
    observe = "the target FPR, and RA less the base for an update form"
    probe = "ppu_fp_load_edge_cross"
    about = "the scalar floating-point loads"
    detail = ("Each case loads one word or doubleword of a three-word array through "
              "one address form from a buffer that is clear around it, at each "
              "effective-address alignment modulo 8 that a word-aligned array allows.")
    observe_text = "f3, and r4 less the buffer for an update form"

    def original(self, src):
        m = re.search(r"uint32_t v\[3\]\s*=\s*\{([^}]*)\}", src)
        if not m:
            raise SystemExit("no data array in the original")
        v = b"".join(struct.pack(">I", c_int(x)) for x in m.group(1).split(","))
        out = []
        for form, base, param in self.parse(src, "TEST_LOAD"):
            ea = self.ea_in_v(base, param)
            n = size_of(form)
            datum = int.from_bytes(v[ea:ea + n], "big")
            for v8 in (0, 4):
                out.append(Tup(form, (("mem", datum),),
                               ((param[0], param[1]), ("ea8", (v8 + ea) % 8)), ()))
        return out

    def committed(self, case):
        d = self.decode_case(case)
        mem = mem_bytes(case)
        if d is None or mem is None or d[0] not in X_LOAD.values() and d[0] not in D_LOAD.values():
            return None
        form, frt, ra, param, ea = d
        rec = ["f%d" % frt] + (["r%d" % ra] if "u" in form[3:] else [])
        if any(r not in case.record for r in rec) or not runs_agree_fp(case, rec):
            return None
        n = size_of(form)
        datum = int.from_bytes(mem[ea:ea + n], "big")
        return [(Tup(form, (("mem", datum),), (param, ("ea8", ea % 8)), ()), True)]

    def emit(self, t):
        words, asm, ins = self.emit_words(t, 3)
        ea = EA_AT + dict(t.params)["ea8"]
        n = size_of(t.form)
        buf = bytearray(ea + n)
        buf[ea:ea + n] = t.ops[0][1].to_bytes(n, "big")
        ins = ins + ["cr=0x0", "xer=0x0", "fpscr=0x0", "mem=0x" + buf.hex()]
        rec = "f3,r4" if "u" in t.form[3:] else "f3"
        return words, asm, ins, rec


class FpStore(FpMem):
    name = "fpstore"
    preset = "the original's 12-byte array clear"
    observe = "the 12 bytes of the array, and RA less the base for an update form"
    probe = "ppu_fp_store_edge_cross"
    about = "the scalar floating-point stores"
    detail = ("Each case stores one FPR value through one address form into a "
              "12-byte array in a clear buffer, at each effective-address alignment "
              "modulo 8 that a word-aligned array allows, and records the array.")
    observe_text = "the doublewords that hold the array, and r4 less the buffer for an update form"

    def original(self, src):
        m = re.search(r"uint64_t n\s*=\s*(0x[0-9A-Fa-f]+)", src)
        if not m:
            raise SystemExit("no datum in the original")
        n = int(m.group(1), 16)
        out = []
        for form, base, param in self.parse(src, "TEST_STORE"):
            at = self.ea_in_v(base, param)
            for v8 in (0, 4):
                out.append(Tup(form, (("frs", n),),
                               ((param[0], param[1]), ("at", at), ("ea8", (v8 + at) % 8)), ()))
        return out

    def committed(self, case):
        d = self.decode_case(case)
        mem = mem_bytes(case)
        if d is None or mem is None or d[0] not in X_STORE.values() and d[0] not in D_STORE.values():
            return None
        form, frs, ra, param, ea = d
        rec = ["r%d" % ra] if "u" in form[3:] else []
        if any(r not in case.record for r in rec) or not runs_agree_fp(case, rec):
            return None
        held = set()
        for r in case.record:
            if r.startswith("m") and runs_agree_fp(case, [r]):
                held.update(range(int(r[1:]), int(r[1:]) + 8))
        ops = (("frs", case.inputs.get("f%d" % frs, 0) & M64),)
        out = []
        for at in range(0, V_BYTES - size_of(form) + 1, 4):
            lo = ea - at
            win = range(lo, lo + V_BYTES)
            if lo < 0 or lo + V_BYTES > 256 or not set(win) <= held:
                continue
            clear = not any(mem[lo:lo + V_BYTES])
            out.append((Tup(form, ops, (param, ("at", at), ("ea8", ea % 8)), ()), clear))
        return out

    def emit(self, t):
        words, asm, ins = self.emit_words(t, 3)
        p = dict(t.params)
        ea = EA_AT + p["ea8"]
        lo = ea - p["at"]
        slots = range(lo // 8 * 8, lo + V_BYTES, 8)
        ins = ins + ["cr=0x0", "xer=0x0", "fpscr=0x0", "f3=0x%016x" % t.ops[0][1], "mem=0x00"]
        rec = (["r4"] if "u" in t.form[3:] else []) + ["m%d" % s for s in slots]
        return words, asm, ins, ",".join(rec)


FAMILIES = {f.name: f for f in (FpArith(), FpCmp(), FpConv(), FpLoad(), FpStore())}
