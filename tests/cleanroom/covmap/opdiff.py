"""Operand-level coverage diff of a clean-room original against the
committed PPU console cases.

Usage (paths are found from this file, so any working directory works):

  opdiff.py <family> --original <src>
      list every tuple the original reaches, one per line
  opdiff.py <family> --diff <src> [--list]
      the per-form count of tuples, of tuples a committed case holds and
      of the remainder; --list also lists each remainder tuple
  opdiff.py <family> --emit <src>
      write the remainder as probes of at most 2,304 cases each:
      build.sh, manifest.toml and cases.tsv under
      tests/micro/ppu/<family probe>[_<n>]/

<family> is arith, cmp, rotate, shift, logical or vecint, a floating-point
family of opdiff_fp.py (fparith, fpcmp, fpconv, fpload, fpstore), or the
RSX family of opdiff_rsx.py (dq), whose remainder probe is written by
hand. Each of those modules states its own tuple. <src> is the original's
source file in the operator-owned tree. The script reads it at run time;
git holds no copy of it. A fresh clone runs every mode once the operator
supplies that tree.

A tuple is (form, operand values, parameters, read state):

- form: the mnemonic with its record bit, as `add.`;
- operand values: the full value of each source register, RA included
  for an insert form;
- parameters: each immediate field (SIMM, UIMM, SH, MB, ME, BF, L);
- read state: the input state the form reads: XER SO for a record form
  or a compare, XER CA for a carry reader, VSCR SAT for a saturating
  vector form.

A committed case holds a tuple when all of these are true:

- its capture under the reference profile exists, and its two runs agree
  on every byte this rule uses;
- one instruction of the case has the tuple's form, operand values,
  parameters and read state;
- its preset matches the original's in full: CR and XER for arith, CR
  and XER SO for cmp, rotate, shift and logical (those originals never
  write XER, and an algebraic shift leaves CA behind), VSCR for vecint;
- the case records each result the original observes: the target
  register, XER and the whole CR for arith, the target register and the
  whole CR for cmp, rotate, shift and logical, and the target VR and the
  VSCR word after the form for vecint.

The report also counts, under `other`, each remainder tuple that a
committed case reaches from a different preset. The emitted probes use
the original's preset, so their cases hold every remainder tuple once
they are captured.

The script uses only the standard library and is ASCII."""
import collections
import hashlib
import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
PPU = os.path.join(ROOT, "tests", "micro", "ppu")
PPU_DIR = PPU.replace("\\", "/") + "/"
PROFILE = "cech20-cex-493"
M64 = (1 << 64) - 1
M32 = 0xFFFFFFFF
CA = 0x20000000
SO = 0x80000000


# ---------------------------------------------------------------- tables

class Case:
    """One row of a committed case table with its two console runs."""

    def __init__(self, table, row, run0, run1):
        self.table = table
        self.id = row[0]
        self.asm = row[1]
        self.words = [int(w, 16) for w in row[2].split(",") if w]
        self.inputs = parse_inputs(row[3])
        self.record = [r for r in row[4].split(",") if r and r != "-"]
        self.run0 = run0
        self.run1 = run1

    def cr(self):
        return self.inputs.get("cr", 0)

    def xer(self):
        return self.inputs.get("xer", 0)


def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" not in kv:
            continue
        k, v = kv.split("=", 1)
        if k == "mem":
            d[k] = v
            continue
        try:
            d[k] = int(v.replace("_", ""), 16)
        except ValueError:
            d[k] = v
    return d


def table_dirs():
    out = []
    for t in sorted(os.listdir(PPU)):
        d = os.path.join(PPU, t)
        if os.path.exists(os.path.join(d, "cases.tsv")) and os.path.exists(
                os.path.join(d, "ps3", PROFILE, "cgov_frame.bin")):
            out.append(t)
    return out


def committed_cases():
    """Every row of every captured PPU case table, with its runs."""
    for t in table_dirs():
        d = os.path.join(PPU, t)
        with open(os.path.join(d, "cases.tsv"), encoding="ascii") as f:
            rows = [l.rstrip("\n").split("\t") for l in f][1:]
        with open(os.path.join(d, "ps3", PROFILE, "cgov_frame.bin"), "rb") as f:
            fr = f.read()
        if not 0 <= len(fr) - (16 + 128 * len(rows)) <= 8:
            continue  # not a case-table frame
        for i, r in enumerate(rows):
            if len(r) < 6:
                continue
            base = 24 + 128 * i
            yield Case(t, r, fr[base:base + 64], fr[base + 64:base + 128])


def slot_bytes(case, reg):
    """The run-0 and run-1 bytes of a recorded register, or None."""
    off = 0
    for r in case.record:
        n = 16 if r.startswith("v") else 8
        if r == reg:
            return case.run0[off:off + n], case.run1[off:off + n]
        off += n
    return None


def runs_agree(case, regs):
    """Both runs agree on XER, CR and each register in `regs`."""
    if case.run0[32:44] != case.run1[32:44]:
        return False
    for r in regs:
        b = slot_bytes(case, r)
        if b is None or b[0] != b[1]:
            return False
    return True


def asm_index():
    """Each instruction word of every committed table, with its asm text."""
    idx = {}
    for t in sorted(os.listdir(PPU)):
        p = os.path.join(PPU, t, "cases.tsv")
        if not os.path.exists(p):
            continue
        with open(p, encoding="ascii") as f:
            for l in list(f)[1:]:
                r = l.rstrip("\n").split("\t")
                if len(r) < 3:
                    continue
                words = [w for w in r[2].split(",") if w]
                texts = [x.strip() for x in r[1].split(";")]
                if len(words) == len(texts):
                    for w, x in zip(words, texts):
                        idx.setdefault(int(w, 16), " ".join(x.split()))
    return idx


# ---------------------------------------------------------------- tuples

Tup = collections.namedtuple("Tup", "form ops params state")


def fmt_val(v, vec=False):
    if vec:
        return "_".join("%08x" % ((v >> s) & M32) for s in (96, 64, 32, 0))
    return "0x%x" % v


def show(t, vec=False):
    ops = " ".join("%s=%s" % (k, fmt_val(v, vec)) for k, v in t.ops)
    par = " ".join("%s=%d" % (k, v) for k, v in t.params)
    st = " ".join("%s=%d" % (k, v) for k, v in t.state)
    return " ".join(x for x in (t.form, ops, par, st) if x)


def src_sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def read_src(path):
    with open(path, encoding="latin-1") as f:
        return f.read()


def int_table(src, name):
    m = re.search(name + r"\[\]\s*=\s*\{(.*?)\};", src, re.S)
    if not m:
        raise SystemExit("no %s table in the original" % name)
    body = re.sub(r"//[^\n]*", "", m.group(1))
    return [int(x, 16) for x in re.findall(r"0x([0-9a-fA-F]+)", body)]


def c_int(s):
    s = s.strip()
    return int(s, 16) if s.lower().startswith(("0x", "-0x")) else int(s)


# ---------------------------------------------------------------- arith

XO_ARITH = {"add": 266, "addc": 10, "adde": 138, "addme": 234, "addze": 202,
            "divd": 489, "divdu": 457, "divw": 491, "divwu": 459,
            "mulhd": 73, "mulhdu": 9, "mulhw": 75, "mulhwu": 11,
            "mulld": 233, "mullw": 235, "neg": 104, "subf": 40, "subfc": 8,
            "subfe": 136, "subfme": 232, "subfze": 200}
XO_ARITH_BY_CODE = {v: k for k, v in XO_ARITH.items()}
ONE_SRC = {"addme", "addze", "neg", "subfme", "subfze"}
NO_OE = {"mulhd", "mulhdu", "mulhw", "mulhwu"}
D_ARITH = {"mulli": 7, "subfic": 8, "addic": 12, "addic.": 13, "addi": 14, "addis": 15}
D_ARITH_BY_CODE = {v: k for k, v in D_ARITH.items()}
CA_READ = {"adde", "addme", "addze", "subfe", "subfme", "subfze"}


class Arith:
    name = "arith"
    preset = "CR=0, XER=0"
    observe = "the target register, XER and the whole CR"
    vec = False
    probe = "ppu_int_arith_edge_cross"
    about = "the fixed-point add, subtract, multiply and divide instructions"
    detail = ("Each two-source form crosses every value of a 16-value 64-bit edge "
              "set with every other; each one-source and immediate form takes each "
              "value, with immediates 0, 1 and -1.")
    preset_text = "CR and XER clear"
    observe_text = "r5, XER and CR"
    layout = "Each run holds r5 at +0, XER at +32, CR at +40 and the mffs result at +48."

    @staticmethod
    def state(form):
        base = form.rstrip(".")
        st = []
        if base in CA_READ:
            st.append(("ca", 0))
        if form.endswith("."):
            st.append(("so", 0))
        return tuple(st)

    def original(self, src):
        vals = int_table(src, "testInts64")
        out = []
        pat = re.compile(r'ITERATE([12])\(__asm__\s*\("([a-z.]+)\s+([^"]*)"\s*:([^;]*)\);')
        for it, form, ops, cons in pat.findall(src):
            nops = len(ops.split(","))
            imm = re.findall(r'"i"\(\s*(-?\w+)\s*\)', cons)
            st = self.state(form)
            if it == "2":
                for a in vals:
                    for b in vals:
                        out.append(Tup(form, (("ra", a), ("rb", b)), (), st))
            elif imm:
                v = c_int(imm[0])
                for a in vals:
                    out.append(Tup(form, (("ra", a),), (("imm", v & 0xFFFF),), st))
            elif nops == 2:
                for a in vals:
                    out.append(Tup(form, (("ra", a),), (), st))
            else:
                raise SystemExit("unread original line: %s %s" % (form, ops))
        return out

    def decode(self, w):
        """(form, dest, sources, params) or None."""
        po = w >> 26
        rt, ra, rb = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        if po in D_ARITH_BY_CODE:
            f = D_ARITH_BY_CODE[po]
            if f in ("addi", "addis") and ra == 0:
                return None  # li / lis: RA reads as zero, another form
            return f, rt, (("ra", ra),), (("imm", w & 0xFFFF),)
        if po != 31:
            return None
        f = XO_ARITH_BY_CODE.get((w >> 1) & 0x1FF)
        if f is None:
            return None
        if (w >> 10) & 1:
            if f in NO_OE:
                return None
            f += "o"
        if f.rstrip("o") in ONE_SRC:
            if rb:
                return None
            srcs = (("ra", ra),)
        else:
            srcs = (("ra", ra), ("rb", rb))
        return f + ("." if w & 1 else ""), rt, srcs, ()

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None:
            return None
        form, rt, srcs, params = d
        dest = "r%d" % rt
        if dest not in case.record or not runs_agree(case, [dest]):
            return None
        ops = tuple((k, case.inputs.get("r%d" % r, 0) & M64) for k, r in srcs)
        xer = case.xer()
        st = []
        if form.rstrip(".") in CA_READ:
            st.append(("ca", (xer >> 29) & 1))
        if form.endswith("."):
            st.append(("so", (xer >> 31) & 1))
        same = case.cr() == 0 and xer == 0
        return [(Tup(form, ops, params, tuple(st)), same)]

    def emit(self, t):
        base = t.form.rstrip(".")
        rc = 1 if t.form.endswith(".") else 0
        ins = ["r3=0x%x" % t.ops[0][1]]
        if base in D_ARITH or t.form in D_ARITH:
            po = D_ARITH[t.form] if t.form in D_ARITH else D_ARITH[base]
            imm = t.params[0][1]
            w = (po << 26) | (5 << 21) | (3 << 16) | imm
            simm = imm - 0x10000 if imm & 0x8000 else imm
            asm = "%s r5, r3, %d" % (t.form, simm)
        else:
            rb = 0 if base in ONE_SRC else 4
            w = (31 << 26) | (5 << 21) | (3 << 16) | (rb << 11) | (XO_ARITH[base] << 1) | rc
            if base in ONE_SRC:
                asm = "%s r5, r3" % t.form
            else:
                asm = "%s r5, r3, r4" % t.form
                ins.append("r4=0x%x" % t.ops[1][1])
        xer = 0
        for k, v in t.state:
            xer |= (CA if k == "ca" else SO) * v
        ins += ["cr=0x0", "xer=0x%x" % xer]
        return w, asm, ins, "r5"


# ---------------------------------------------------------------- cmp

class Cmp:
    name = "cmp"
    preset = "CR=0; XER is not written, and its SO bit reads 0"
    observe = "the whole CR"
    vec = False
    probe = "ppu_int_compare_edge_cross"
    about = "the fixed-point compare instructions in both widths"
    detail = ("Each register form crosses every value of a 16-value 64-bit edge set "
              "with every other; each immediate form takes each value with six "
              "immediates. Each case writes one of the eight CR fields.")
    preset_text = "CR and XER clear"
    observe_text = "XER and CR"
    layout = "Each run holds XER at +32, CR at +40 and the mffs result at +48."

    def original(self, src):
        vals = int_table(src, "testInts64")
        out = []
        pat = re.compile(r'ITERATE([12])\(__asm__\s*\("(cmpli|cmpi|cmpl|cmp)\s+cr(\d),%0,%1,%2"\s*:([^;]*)\);')
        for it, mn, bf, cons in pat.findall(src):
            imm = re.findall(r'"i"\(\s*(-?\w+)\s*\)', cons)
            L = c_int(imm[0])
            form = self.canon(mn, L)
            par = [("bf", int(bf))]
            if it == "2":
                for a in vals:
                    for b in vals:
                        out.append(Tup(form, (("ra", a), ("rb", b)), tuple(par), (("so", 0),)))
            else:
                par.append(("imm", c_int(imm[1]) & 0xFFFF))
                for a in vals:
                    out.append(Tup(form, (("ra", a),), tuple(par), (("so", 0),)))
        return out

    @staticmethod
    def canon(mn, L):
        w = "d" if L else "w"
        return {"cmp": "cmp" + w, "cmpl": "cmpl" + w,
                "cmpi": "cmp%si" % w, "cmpli": "cmpl%si" % w}[mn]

    def decode(self, w):
        po = w >> 26
        bf, L = (w >> 23) & 7, (w >> 21) & 1
        if (w >> 22) & 1:
            return None
        ra, rb = (w >> 16) & 31, (w >> 11) & 31
        if po == 11:
            return self.canon("cmpi", L), (("ra", ra),), (("bf", bf), ("imm", w & 0xFFFF))
        if po == 10:
            return self.canon("cmpli", L), (("ra", ra),), (("bf", bf), ("imm", w & 0xFFFF))
        if po == 31 and not w & 1:
            xo = (w >> 1) & 0x3FF
            if xo in (0, 32):
                return (self.canon("cmp" if xo == 0 else "cmpl", L),
                        (("ra", ra), ("rb", rb)), (("bf", bf),))
        return None

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None or not runs_agree(case, []):
            return None
        form, srcs, params = d
        ops = tuple((k, case.inputs.get("r%d" % r, 0) & M64) for k, r in srcs)
        st = (("so", (case.xer() >> 31) & 1),)
        same = case.cr() == 0 and not case.xer() & SO
        return [(Tup(form, ops, params, st), same)]

    def emit(self, t):
        p = dict(t.params)
        L = 1 if "d" in t.form[3:] else 0
        bf = p["bf"]
        ins = ["r3=0x%x" % t.ops[0][1]]
        if t.form.endswith("i"):
            po = 10 if t.form.startswith("cmpl") else 11
            w = (po << 26) | (bf << 23) | (L << 21) | (3 << 16) | p["imm"]
            imm = p["imm"]
            if po == 11 and imm & 0x8000:
                imm -= 0x10000
            asm = "%s cr%d, r3, %d" % (t.form, bf, imm)
        else:
            xo = 32 if t.form.startswith("cmpl") else 0
            w = (31 << 26) | (bf << 23) | (L << 21) | (3 << 16) | (4 << 11) | (xo << 1)
            asm = "%s cr%d, r3, r4" % (t.form, bf)
            ins.append("r4=0x%x" % t.ops[1][1])
        ins += ["cr=0x0", "xer=0x%x" % (SO * t.state[0][1])]
        return w, asm, ins, "-"


# ---------------------------------------------------------------- rotate

ROT_PARAMS = {"rlwinm": ("sh", "mb", "me"), "rlwimi": ("sh", "mb", "me"),
              "rlwnm": ("mb", "me"), "rldicl": ("sh", "mb"), "rldicr": ("sh", "me"),
              "rldic": ("sh", "mb"), "rldimi": ("sh", "mb"), "rldcl": ("mb",),
              "rldcr": ("me",)}
REG_SHIFT = {"rlwnm", "rldcl", "rldcr"}
INSERT = {"rlwimi", "rldimi"}


def md_field(m6):
    return ((m6 & 31) << 1) | (m6 >> 5)


class Rotate:
    name = "rotate"
    preset = ("CR=0; XER is not written, and its SO bit reads 0; an insert "
              "form's RA holds the RS value (the original names one register for both)")
    observe = "the target register and the whole CR"
    vec = False
    probe = "ppu_rotate_edge_cross"
    about = "the fixed-point rotate instructions"
    detail = ("Each register-shift form crosses every value of a 16-value 64-bit "
              "edge set with every other, at mask bounds of 0, 1 and the top bit; each "
              "immediate form takes each value at shifts and mask bounds of 0, 1 and "
              "the top bit. An insert form starts with its target equal to its source.")
    preset_text = "CR and XER clear"
    observe_text = "r5, XER and CR"
    layout = "Each run holds r5 at +0, XER at +32, CR at +40 and the mffs result at +48."

    @staticmethod
    def state(form):
        return (("so", 0),) if form.endswith(".") else ()

    def original(self, src):
        vals = int_table(src, "testInts64")
        out = []
        it_pat = re.compile(r'ITERATE([12])\(__asm__\s*\("(r[a-z]+\.?)\s+%0,[^"]*"\s*:([^;]*)\);')
        for it, form, cons in it_pat.findall(src):
            imm = [c_int(x) for x in re.findall(r'"i"\(\s*(-?\w+)\s*\)', cons)]
            base = form.rstrip(".")
            out += self.expand(form, vals, imm, two=(it == "2"))
        # The pairwise macro: its body lists the (SH, MB, ME) order per line.
        mac = re.search(r"#define PAIRWISE3\(name, a, b, c\)(.*?)\n\n", src, re.S)
        if not mac:
            raise SystemExit("no pairwise macro in the original")
        order = re.findall(r'"i"\((\w)\), "i"\((\w)\), "i"\((\w)\)\)', mac.group(1))
        for form, a, b, c in re.findall(r'PAIRWISE3\("(r[a-z]+\.?)\s*",\s*(\d+),\s*(\d+),\s*(\d+)\);', src):
            env = {"a": int(a), "b": int(b), "c": int(c)}
            for x, y, z in order:
                out += self.expand(form, vals, [env[x], env[y], env[z]], two=False)
        return out

    def expand(self, form, vals, imm, two):
        base = form.rstrip(".")
        names = ROT_PARAMS[base]
        par = tuple(zip(names, imm))
        st = self.state(form)
        out = []
        for s in vals:
            if two:
                for b in vals:
                    out.append(Tup(form, (("rs", s), ("rb", b)), par, st))
            elif base in INSERT:
                out.append(Tup(form, (("rs", s), ("ra", s)), par, st))
            else:
                out.append(Tup(form, (("rs", s),), par, st))
        return out

    def decode(self, w):
        po = w >> 26
        rs, ra, f3 = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        rc = "." if w & 1 else ""
        if po in (20, 21, 23):
            mb, me = (w >> 6) & 31, (w >> 1) & 31
            f = {20: "rlwimi", 21: "rlwinm", 23: "rlwnm"}[po]
            if po == 23:
                return f + rc, rs, ra, f3, (("mb", mb), ("me", me))
            return f + rc, rs, ra, None, (("sh", f3), ("mb", mb), ("me", me))
        if po == 30:
            fld = (w >> 5) & 63
            m6 = ((fld & 1) << 5) | (fld >> 1)
            xo3 = (w >> 2) & 7
            if xo3 < 4:
                sh = (((w >> 1) & 1) << 5) | f3
                f = ["rldicl", "rldicr", "rldic", "rldimi"][xo3]
                return f + rc, rs, ra, None, ((("sh", sh), (ROT_PARAMS[f][1], m6)))
            xo4 = (w >> 1) & 15
            if xo4 in (8, 9):
                f = ["rldcl", "rldcr"][xo4 - 8]
                return f + rc, rs, ra, f3, ((ROT_PARAMS[f][0], m6),)
        return None

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None:
            return None
        form, rs, ra, rb, params = d
        dest = "r%d" % ra
        if dest not in case.record or not runs_agree(case, [dest]):
            return None
        g = lambda r: case.inputs.get("r%d" % r, 0) & M64
        ops = [("rs", g(rs))]
        if rb is not None:
            ops.append(("rb", g(rb)))
        if form.rstrip(".") in INSERT:
            ops.append(("ra", g(ra)))
        st = (("so", (case.xer() >> 31) & 1),) if form.endswith(".") else ()
        same = case.cr() == 0 and not case.xer() & SO
        return [(Tup(form, tuple(ops), params, st), same)]

    def emit(self, t):
        base = t.form.rstrip(".")
        rc = 1 if t.form.endswith(".") else 0
        p = dict(t.params)
        o = dict(t.ops)
        ins = ["r3=0x%x" % o["rs"]]
        if base in INSERT:
            ins.append("r5=0x%x" % o["ra"])
        if base in REG_SHIFT:
            ins.append("r4=0x%x" % o["rb"])
        if base.startswith("rlw"):
            po = {"rlwimi": 20, "rlwinm": 21, "rlwnm": 23}[base]
            f3 = 4 if base == "rlwnm" else p["sh"]
            w = (po << 26) | (3 << 21) | (5 << 16) | (f3 << 11) | (p["mb"] << 6) | (p["me"] << 1) | rc
            mid = "r4" if base == "rlwnm" else str(p["sh"])
            asm = "%s r5, r3, %s, %d, %d" % (t.form, mid, p["mb"], p["me"])
        elif base in ("rldcl", "rldcr"):
            m6 = p[ROT_PARAMS[base][0]]
            xo4 = 8 if base == "rldcl" else 9
            w = (30 << 26) | (3 << 21) | (5 << 16) | (4 << 11) | (md_field(m6) << 5) | (xo4 << 1) | rc
            asm = "%s r5, r3, r4, %d" % (t.form, m6)
        else:
            sh = p["sh"]
            m6 = p[ROT_PARAMS[base][1]]
            xo3 = ["rldicl", "rldicr", "rldic", "rldimi"].index(base)
            w = ((30 << 26) | (3 << 21) | (5 << 16) | ((sh & 31) << 11) | (md_field(m6) << 5)
                 | (xo3 << 2) | ((sh >> 5) << 1) | rc)
            asm = "%s r5, r3, %d, %d" % (t.form, sh, m6)
        ins += ["cr=0x0", "xer=0x%x" % (SO * dict(t.state).get("so", 0))]
        return w, asm, ins, "r5"


# ---------------------------------------------------------------- shift

XO_SHIFT = {"slw": 24, "srw": 536, "sld": 27, "srd": 539, "sraw": 792, "srad": 794,
            "srawi": 824}
XO_SHIFT_BY_CODE = {v: k for k, v in XO_SHIFT.items()}


class Shift:
    name = "shift"
    preset = "CR=0; XER is not written, and its SO bit reads 0"
    observe = "the target register and the whole CR"
    vec = False
    probe = "ppu_shift_edge_cross"
    about = "the fixed-point shift instructions"
    detail = ("Each register form crosses every value of a 16-value 64-bit edge set "
              "with every other as the count; each immediate form takes each value at "
              "shifts 0, 1 and the top bit.")
    preset_text = "CR and XER clear"
    observe_text = "r5, XER and CR"
    layout = "Each run holds r5 at +0, XER at +32, CR at +40 and the mffs result at +48."

    @staticmethod
    def state(form):
        return (("so", 0),) if form.endswith(".") else ()

    def original(self, src):
        vals = int_table(src, "testInts64")
        out = []
        pat = re.compile(r'ITERATE([12])\(__asm__\s*\("(s[a-z]+\.?)\s+%0,[^"]*"\s*:([^;]*)\);')
        for it, form, cons in pat.findall(src):
            imm = [c_int(x) for x in re.findall(r'"i"\(\s*(-?\w+)\s*\)', cons)]
            st = self.state(form)
            for s in vals:
                if it == "2":
                    for b in vals:
                        out.append(Tup(form, (("rs", s), ("rb", b)), (), st))
                else:
                    out.append(Tup(form, (("rs", s),), (("sh", imm[0]),), st))
        return out

    def decode(self, w):
        if w >> 26 != 31:
            return None
        rs, ra, f3 = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        rc = "." if w & 1 else ""
        if (w >> 2) & 0x1FF == 413:
            return "sradi" + rc, rs, ra, None, (("sh", (((w >> 1) & 1) << 5) | f3),)
        f = XO_SHIFT_BY_CODE.get((w >> 1) & 0x3FF)
        if f is None:
            return None
        if f == "srawi":
            return f + rc, rs, ra, None, (("sh", f3),)
        return f + rc, rs, ra, f3, ()

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None:
            return None
        form, rs, ra, rb, params = d
        dest = "r%d" % ra
        if dest not in case.record or not runs_agree(case, [dest]):
            return None
        g = lambda r: case.inputs.get("r%d" % r, 0) & M64
        ops = [("rs", g(rs))]
        if rb is not None:
            ops.append(("rb", g(rb)))
        st = (("so", (case.xer() >> 31) & 1),) if form.endswith(".") else ()
        same = case.cr() == 0 and not case.xer() & SO
        return [(Tup(form, tuple(ops), params, st), same)]

    def emit(self, t):
        base = t.form.rstrip(".")
        rc = 1 if t.form.endswith(".") else 0
        o = dict(t.ops)
        ins = ["r3=0x%x" % o["rs"]]
        if base == "sradi":
            sh = t.params[0][1]
            w = (31 << 26) | (3 << 21) | (5 << 16) | ((sh & 31) << 11) | (413 << 2) | ((sh >> 5) << 1) | rc
            asm = "%s r5, r3, %d" % (t.form, sh)
        elif base == "srawi":
            sh = t.params[0][1]
            w = (31 << 26) | (3 << 21) | (5 << 16) | (sh << 11) | (824 << 1) | rc
            asm = "%s r5, r3, %d" % (t.form, sh)
        else:
            w = (31 << 26) | (3 << 21) | (5 << 16) | (4 << 11) | (XO_SHIFT[base] << 1) | rc
            asm = "%s r5, r3, r4" % t.form
            ins.append("r4=0x%x" % o["rb"])
        ins += ["cr=0x0", "xer=0x%x" % (SO * dict(t.state).get("so", 0))]
        return w, asm, ins, "r5"


# ---------------------------------------------------------------- logical

XO_LOGIC = {"and": 28, "andc": 60, "nor": 124, "eqv": 284, "xor": 316, "orc": 412,
            "or": 444, "nand": 476, "cntlzw": 26, "cntlzd": 58, "extsh": 922,
            "extsb": 954, "extsw": 986}
XO_LOGIC_BY_CODE = {v: k for k, v in XO_LOGIC.items()}
UNARY_LOGIC = {"cntlzw", "cntlzd", "extsh", "extsb", "extsw"}
D_LOGIC = {"ori": 24, "oris": 25, "xori": 26, "xoris": 27, "andi.": 28, "andis.": 29}
D_LOGIC_BY_CODE = {v: k for k, v in D_LOGIC.items()}


class Logical:
    name = "logical"
    preset = "CR=0; XER is not written, and its SO bit reads 0"
    observe = "the target register and the whole CR"
    vec = False
    probe = "ppu_logical_edge_cross"
    about = ("the fixed-point logical, count-leading-zeros and sign-extend "
             "instructions")
    detail = ("Each two-source form crosses every value of a 16-value 64-bit edge "
              "set with every other; each one-source form takes each value, and each "
              "immediate form takes each value with immediates 0, 1 and 0xffff.")
    preset_text = "CR and XER clear"
    observe_text = "r5, XER and CR"
    layout = "Each run holds r5 at +0, XER at +32, CR at +40 and the mffs result at +48."

    @staticmethod
    def state(form):
        return (("so", 0),) if form.endswith(".") else ()

    def original(self, src):
        vals = int_table(src, "testInts64")
        out = []
        pat = re.compile(r'ITERATE([12])\(__asm__\s*\("([a-z.]+)\s+%0,[^"]*"\s*:([^;]*)\);')
        for it, form, cons in pat.findall(src):
            imm = [c_int(x) for x in re.findall(r'"i"\(\s*(-?\w+)\s*\)', cons)]
            st = self.state(form)
            for s in vals:
                if it == "2":
                    for b in vals:
                        out.append(Tup(form, (("rs", s), ("rb", b)), (), st))
                elif imm:
                    out.append(Tup(form, (("rs", s),), (("imm", imm[0] & 0xFFFF),), st))
                elif form.rstrip(".") in UNARY_LOGIC:
                    out.append(Tup(form, (("rs", s),), (), st))
                else:
                    raise SystemExit("unread original line: %s" % form)
        return out

    def decode(self, w):
        """(form, rs, ra, rb or None, params) or None."""
        po = w >> 26
        rs, ra, rb = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        if po in D_LOGIC_BY_CODE:
            return D_LOGIC_BY_CODE[po], rs, ra, None, (("imm", w & 0xFFFF),)
        if po != 31:
            return None
        f = XO_LOGIC_BY_CODE.get((w >> 1) & 0x3FF)
        if f is None:
            return None
        rc = "." if w & 1 else ""
        if f in UNARY_LOGIC:
            if rb:
                return None
            return f + rc, rs, ra, None, ()
        return f + rc, rs, ra, rb, ()

    def committed(self, case):
        if len(case.words) != 1 or "mem" in case.inputs:
            return None
        d = self.decode(case.words[0])
        if d is None:
            return None
        form, rs, ra, rb, params = d
        dest = "r%d" % ra
        if dest not in case.record or not runs_agree(case, [dest]):
            return None
        g = lambda r: case.inputs.get("r%d" % r, 0) & M64
        ops = [("rs", g(rs))]
        if rb is not None:
            ops.append(("rb", g(rb)))
        st = (("so", (case.xer() >> 31) & 1),) if form.endswith(".") else ()
        same = case.cr() == 0 and not case.xer() & SO
        return [(Tup(form, tuple(ops), params, st), same)]

    def emit(self, t):
        base = t.form.rstrip(".")
        o = dict(t.ops)
        ins = ["r3=0x%x" % o["rs"]]
        if t.form in D_LOGIC:
            imm = t.params[0][1]
            w = (D_LOGIC[t.form] << 26) | (3 << 21) | (5 << 16) | imm
            asm = "%s r5, r3, 0x%x" % (t.form, imm)
        else:
            rc = 1 if t.form.endswith(".") else 0
            rb = 0 if base in UNARY_LOGIC else 4
            w = (31 << 26) | (3 << 21) | (5 << 16) | (rb << 11) | (XO_LOGIC[base] << 1) | rc
            if base in UNARY_LOGIC:
                asm = "%s r5, r3" % t.form
            else:
                asm = "%s r5, r3, r4" % t.form
                ins.append("r4=0x%x" % o["rb"])
        ins += ["cr=0x0", "xer=0x%x" % (SO * dict(t.state).get("so", 0))]
        return w, asm, ins, "r5"


# ---------------------------------------------------------------- vecint

XO_VEC = {"vaddubm": 0, "vadduhm": 64, "vadduwm": 128, "vaddcuw": 384,
          "vaddubs": 512, "vadduhs": 576, "vadduws": 640, "vaddsbs": 768,
          "vaddshs": 832, "vaddsws": 896, "vsububm": 1024, "vsubuhm": 1088,
          "vsubuwm": 1152, "vsubcuw": 1408, "vsububs": 1536, "vsubuhs": 1600,
          "vsubuws": 1664, "vsubsbs": 1792, "vsubshs": 1856, "vsubsws": 1920,
          "vmaxub": 2, "vmaxuh": 66, "vmaxuw": 130, "vmaxsb": 258, "vmaxsh": 322,
          "vmaxsw": 386, "vminub": 514, "vminuh": 578, "vminuw": 642,
          "vminsb": 770, "vminsh": 834, "vminsw": 898, "vavgub": 1026,
          "vavguh": 1090, "vavguw": 1154, "vavgsb": 1282, "vavgsh": 1346,
          "vavgsw": 1410, "vmuloub": 8, "vmulouh": 72, "vmulosb": 264,
          "vmulosh": 328, "vmuleub": 520, "vmuleuh": 584, "vmulesb": 776,
          "vmulesh": 840, "vsum4ubs": 1544, "vsum4sbs": 1800, "vsum4shs": 1608,
          "vsum2sws": 1672, "vsumsws": 1928}
VEC_BY_CODE = {v: k for k, v in XO_VEC.items()}
MTVSCR = 1604
MFVSCR = 1540
VSPLTISW = 908


def vec_saturates(m):
    """The form may set VSCR SAT."""
    return bool(re.fullmatch(r"v(add|sub)[us][bhw]s|vsum.*", m))


def splat(x):
    return (x << 96) | (x << 64) | (x << 32) | x


class Vecint:
    name = "vecint"
    preset = "VSCR=0 (NJ 0, SAT 0)"
    observe = "the target VR and the VSCR word after the form"
    vec = True
    probe = "ppu_vec_int_edge_cross"
    about = "the VMX integer arithmetic instructions"
    detail = ("Each form crosses every word of a 16-word edge set with every other: "
              "the first source repeats one word in all four words, and the second "
              "holds another word in words 0 and 1 and zero in words 2 and 3.")
    preset_text = "VSCR clear (NJ 0, SAT 0), written by mtvscr from v13"
    observe_text = "v3 and the VR that mfvscr writes"
    layout = ("The four slots of a case hold the 16 bytes of the result VR v3, then "
              "the 16 bytes of the VR that mfvscr wrote, whose low word is VSCR.")

    @staticmethod
    def state(form):
        return (("sat", 0),) if vec_saturates(form) else ()

    def original(self, src):
        vals = int_table(src, "testInts")
        forms = [f for f in re.findall(r"vec_(v[a-z0-9]+)\(", src) if f in XO_VEC]
        out = []
        for m in forms:
            for x in vals:
                for y in vals:
                    a = splat(x)
                    b = (y << 96) | (y << 64)
                    out.append(Tup(m, (("va", a), ("vb", b)), (), self.state(m)))
        return out

    def committed(self, case):
        import covmap_vecint  # the console-checked element model
        if "mem" in case.inputs:
            return None
        vr = {k: v for k, v in case.inputs.items()
              if k.startswith("v") and isinstance(v, int)}
        vscr = None  # unknown until the case writes it
        ev = []
        for w in case.words:
            if w >> 26 != 4:
                return None
            xo = w & 0x7FF
            d, a, b = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
            if xo == MTVSCR:
                vscr = vr.get("v%d" % b, 0) & 0x00010001
                ev.append(("mtvscr",))
            elif xo == MFVSCR:
                if vscr is None:
                    return None
                vr["v%d" % d] = vscr
                ev.append(("mfvscr", "v%d" % d))
            elif xo == VSPLTISW:
                imm = a - 32 if a & 16 else a
                vr["v%d" % d] = splat(imm & M32)
                ev.append(("splat",))
            elif xo in VEC_BY_CODE:
                m = VEC_BY_CODE[xo]
                va, vb = vr.get("v%d" % a, 0), vr.get("v%d" % b, 0)
                res, sat, _ = covmap_vecint.compute(m, va, vb)
                ev.append(("op", m, "v%d" % d, va, vb, vscr))
                if sat and vscr is not None:
                    vscr |= 1
                vr["v%d" % d] = res
            else:
                return None
        last = {}
        for i, e in enumerate(ev):
            if e[0] in ("op", "mfvscr"):
                last[e[2] if e[0] == "op" else e[1]] = i
        out = []
        for i, e in enumerate(ev):
            if e[0] != "op":
                continue
            _, m, dst, va, vb, vin = e
            if vin is None or last.get(dst) != i or dst not in case.record:
                continue
            seen = None
            for j in range(i + 1, len(ev)):
                f = ev[j]
                if f[0] == "mtvscr" or (f[0] == "op" and vec_saturates(f[1])):
                    break
                if f[0] == "mfvscr":
                    if last.get(f[1]) == j and f[1] in case.record:
                        seen = f[1]
                    break
            if seen is None or not runs_agree(case, [dst, seen]):
                continue
            st = (("sat", vin & 1),) if vec_saturates(m) else ()
            out.append((Tup(m, (("va", va), ("vb", vb)), (), st), vin == 0))
        return out

    def emit(self, t):
        o = dict(t.ops)
        op = (4 << 26) | (3 << 21) | (1 << 16) | (2 << 11) | XO_VEC[t.form]
        words = [(4 << 26) | (13 << 11) | MTVSCR, op, (4 << 26) | (4 << 21) | MFVSCR]
        asm = "mtvscr v13; %s v3, v1, v2; mfvscr v4" % t.form
        vscr = dict(t.state).get("sat", 0)
        ins = ["v1=0x" + fmt_val(o["va"], True), "v2=0x" + fmt_val(o["vb"], True),
               "v13=0x" + fmt_val(vscr, True), "cr=0x0", "xer=0x0"]
        return words, asm, ins, "v3,v4"


FAMILIES = {f.name: f for f in (Arith(), Cmp(), Rotate(), Shift(), Vecint(), Logical())}


# ---------------------------------------------------------------- driver

def index_committed(fam):
    held = collections.defaultdict(lambda: [set(), False])
    for case in committed_cases():
        got = fam.committed(case)
        if not got:
            continue
        for t, same in got:
            h = held[t]
            h[0].add(case.table)
            h[1] = h[1] or same
    return held


def diff(fam, src, listing):
    """The report text and the remainder tuples, in the original's order."""
    orig = fam.original(read_src(src))
    # A family whose committed cases are not PPU case tables indexes
    # them itself.
    held = fam.index() if hasattr(fam, "index") else index_committed(fam)
    per = collections.OrderedDict()
    rem = []
    tables = collections.defaultdict(set)
    seen = set()
    dups = 0
    for t in orig:
        if t in seen:
            dups += 1
            continue
        seen.add(t)
        c = per.setdefault(t.form, [0, 0, 0, 0])
        c[0] += 1
        h = held.get(t)
        if h and h[1]:
            c[1] += 1
            tables[t.form] |= h[0]
        else:
            if h:
                c[2] += 1
            c[3] += 1
            rem.append(t)
    out = []
    out.append("operand-level diff, family %s" % fam.name)
    out.append("original: %s sha256 %s" % (os.path.basename(src), src_sha(src)))
    if hasattr(fam, "committed_text"):
        out.append(fam.committed_text())
    else:
        out.append("committed: %d captured PPU case tables, profile %s"
                   % (len(table_dirs()), PROFILE))
    out.append("original presets: %s" % fam.preset)
    out.append("original observes: %s" % fam.observe)
    out.append("tuple: form, operand values, parameters, read state")
    out.append("held: a committed case has the tuple, the original's preset in full, "
               "and records what the original observes")
    out.append("other: the tuple is in a committed case whose preset differs (not held)")
    if dups:
        out.append("original tuples repeated: %d (counted once)" % dups)
    out.append("")
    out.append("%-10s %7s %7s %7s %9s  %s" % ("form", "tuples", "held", "other", "remainder", "held by"))
    tot = [0, 0, 0, 0]
    for f, c in per.items():
        out.append("%-10s %7d %7d %7d %9d  %s" % (f, c[0], c[1], c[2], c[3],
                                                ",".join(sorted(tables[f])) or "-"))
        tot = [x + y for x, y in zip(tot, c)]
    out.append("%-10s %7d %7d %7d %9d" % ("total", tot[0], tot[1], tot[2], tot[3]))
    lines = [show(t, fam.vec) for t in rem]
    blob = "".join(l + "\n" for l in lines).encode("ascii")
    out.append("remainder: %d tuple(s), listing sha256 %s" % (len(rem), hashlib.sha256(blob).hexdigest()))
    if listing:
        out += lines
    return "\n".join(out) + "\n", rem


# The most cases one probe takes: nine whole vector forms, a frame of
# 294,928 bytes, inside the 300,000-byte budget of one capture.
PACK = 2304

BUILD_SH = """#!/bin/bash
{head}
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME={name}
. "${{COMMON:-/src/../../support/common}}/build_microtest.sh"
"""

MANIFEST = """[test]
name = "{name}"

{about}

[observe]
{layout}
memory_regions = [
  {{ name = "result", addr = 0, size = {size} }},
]

[expect]
outcome = "completed"

[ps3]
timeout_ms = 60000
"""


def packs(rem):
    """The remainder cut into probes of at most PACK cases, whole forms
    together while they fit, in the original's order."""
    by_form = collections.OrderedDict()
    for t in rem:
        by_form.setdefault(t.form, []).append(t)
    out, cur = [], []
    for ts in by_form.values():
        while ts:
            if cur and len(cur) + len(ts) > PACK:
                out.append(cur)
                cur = []
            take = ts[:PACK - len(cur)]
            ts = ts[len(take):]
            cur += take
    if cur:
        out.append(cur)
    return out


def write(path, text):
    with open(path, "w", encoding="ascii", newline="\n") as f:
        f.write(text)


def emit(fam, src):
    """Write each probe of the remainder: build.sh, manifest.toml and
    cases.tsv under tests/micro/ppu/<probe prefix>_<n>/."""
    _, rem = diff(fam, src, False)
    known = asm_index()
    made = []
    ps = packs(rem)
    for k, pack in enumerate(ps, 1):
        name = fam.probe if len(ps) == 1 else "%s_%d" % (fam.probe, k)
        d = os.path.join(PPU, name)
        os.makedirs(os.path.join(d, "ppu"), exist_ok=True)
        seq = collections.Counter()
        rows = ["id\tasm\twords\tinputs\trecord\tmay_end_process"]
        for t in pack:
            words, asm, ins, rec = fam.emit(t)
            if not isinstance(words, list):
                words = [words]
            texts = [x.strip() for x in asm.split(";")]
            texts = [known.get(w, x) for w, x in zip(words, texts)]
            tag = t.form.replace(".", "_rc")
            seq[tag] += 1
            rows.append("%s_%04d\t%s\t%s\t%s\t%s\t0" % (
                tag, seq[tag], "; ".join(texts), ",".join("0x%08x" % w for w in words),
                ",".join(ins), rec))
        forms = list(collections.OrderedDict.fromkeys(t.form for t in pack))
        listed = ", ".join(forms[:-1]) + " and " + forms[-1] if len(forms) > 1 else forms[0]
        what = "%s: %s" % (fam.about, listed)
        what = what if what.endswith(".") else what + "."
        about = ("A hardware probe of %s %s Every case starts from %s, and the console "
                 "records %s. cases.tsv lists the %d cases. The console capture is the "
                 "answer; no emulator runs it." % (what, fam.detail, fam.preset_text,
                                                   fam.observe_text, len(pack)))
        layout = ("The cgov_cases.h frame: a 16-byte header, then two 64-byte runs per "
                  "case. " + fam.layout)
        write(os.path.join(d, "cases.tsv"), "\n".join(rows) + "\n")
        write(os.path.join(d, "build.sh"), BUILD_SH.format(
            name=name, head=comment("Build the %s probe: %s" % (name, what))))
        write(os.path.join(d, "manifest.toml"), MANIFEST.format(
            name=name, about=comment(about), layout=comment(layout),
            size=16 + 128 * len(pack)))
        made.append((name, len(pack)))
    return made


def comment(text):
    """`text` as `# ` comment lines of at most 72 columns."""
    lines, cur = [], ""
    for w in text.split():
        if cur and len(cur) + 1 + len(w) > 70:
            lines.append(cur)
            cur = w
        else:
            cur = w if not cur else cur + " " + w
    lines.append(cur)
    return "\n".join("# " + l for l in lines)


def families():
    """Every family: this module's, the floating-point ones of
    opdiff_fp.py and the RSX one of opdiff_rsx.py."""
    import opdiff_fp
    import opdiff_rsx
    fams = dict(FAMILIES)
    fams.update(opdiff_fp.FAMILIES)
    fams.update(opdiff_rsx.FAMILIES)
    return fams


def main(argv):
    fams = families()
    if len(argv) < 3 or argv[0] not in fams:
        raise SystemExit(__doc__)
    fam = fams[argv[0]]
    mode, src = argv[1], argv[2]
    if mode == "--original":
        for t in fam.original(read_src(src)):
            print(show(t, fam.vec))
    elif mode == "--diff":
        text, _ = diff(fam, src, "--list" in argv[3:])
        sys.stdout.write(text)
    elif mode == "--emit" and len(argv) == 3:
        if not hasattr(fam, "emit"):
            raise SystemExit("family %s has no emit mode: its remainder probe is "
                             "written by hand" % fam.name)
        for name, n in emit(fam, src):
            print("%s: %d case(s)" % (name, n))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
