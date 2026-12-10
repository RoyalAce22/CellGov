"""Per-class coverage map of the vector integer add, subtract, carry,
multiply even/odd, sum-across, average, maximum and minimum forms in
committed PPU sweeps, read from their console captures.

Usage:
  covmap_vecint.py <table> [<table> ...]      map the committed tables
  covmap_vecint.py --class-original <src.cpp> classes of an original case
  covmap_vecint.py --class-diff <src.cpp> <table> ...
                                              classes no table holds
  covmap_vecint.py --original|--diff|--emit <src.cpp> ...
                                              the operand-level modes of
                                              opdiff.py, family vecint

Each case is simulated word by word (vspltisw, mtvscr, mfvscr and the 52
target forms); a case holding any other word is skipped and counted. The
recorded VRs are recomputed and compared with the console's run 0, and
run 0 with run 1. A form's element classes count only when its result
reaches a recorded VR; its VSCR classes count only when a later mfvscr
that reaches a recorded VR follows it with no other saturating form in
between.

The --class-original mode reads only the test-value table and the list of
forms of the original's source and applies the same classifier to its
operand pairs, so the two sides are classified by one function."""
import collections
import re
import struct
import sys

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

W = {"b": 8, "h": 16, "w": 32}


def split(v, bits):
    """128-bit int -> list of elements, element 0 most significant."""
    n = 128 // bits
    m = (1 << bits) - 1
    return [(v >> (128 - bits * (i + 1))) & m for i in range(n)]


def join(el, bits):
    v = 0
    for e in el:
        v = (v << bits) | (e & ((1 << bits) - 1))
    return v


def sx(x, bits):
    return x - (1 << bits) if x >> (bits - 1) & 1 else x


def clamp(x, lo, hi):
    if x > hi:
        return hi, "sat_pos"
    if x < lo:
        return lo, "sat_neg"
    return x, None


def form_info(m):
    """(family, element bits, signed) for a target mnemonic, or None."""
    r = re.fullmatch(r"v(add|sub)([us])([bhw])([ms])", m)
    if r:
        op, s, z, ms = r.groups()
        return ("addsub_" + ms, op, W[z], s == "s")
    if m in ("vaddcuw", "vsubcuw"):
        return ("carry", m[1:4], 32, False)
    r = re.fullmatch(r"vmul([eo])([us])([bh])", m)
    if r:
        eo, s, z = r.groups()
        return ("mul", eo, W[z], s == "s")
    if m == "vsumsws":
        return ("sum", "all", 32, True)
    if m == "vsum2sws":
        return ("sum", "half", 32, True)
    r = re.fullmatch(r"vsum4([us])([bh])s", m)
    if r:
        s, z = r.groups()
        return ("sum", "quad", W[z], s == "s")
    r = re.fullmatch(r"v(avg|max|min)([us])([bhw])", m)
    if r:
        op, s, z = r.groups()
        return (op, op, W[z], s == "s")
    return None


TARGETS = (
    ["vaddsbs", "vaddshs", "vaddsws", "vaddubm", "vadduhm", "vadduwm",
     "vaddubs", "vadduhs", "vadduws", "vaddcuw", "vsubsbs", "vsubshs",
     "vsubsws", "vsububm", "vsubuhm", "vsubuwm", "vsububs", "vsubuhs",
     "vsubuws", "vsubcuw", "vmuloub", "vmulouh", "vmulosb", "vmulosh",
     "vmuleub", "vmuleuh", "vmulesb", "vmulesh", "vsumsws", "vsum2sws",
     "vsum4ubs", "vsum4sbs", "vsum4shs"]
    + ["v%s%s%s" % (o, s, z) for o in ("avg", "max", "min")
       for s in "us" for z in "bhw"])


def is_sat_form(m):
    f = form_info(m)
    return f[0] in ("addsub_s", "sum")


def compute(m, a, b):
    """-> (result, sat, element-class set)."""
    fam, op, bits, signed = form_info(m)
    cl = set()
    sat = False
    mask = (1 << bits) - 1
    if fam in ("addsub_m", "addsub_s", "carry", "avg", "max", "min"):
        ea, eb = split(a, bits), split(b, bits)
        out = []
        for x, y in zip(ea, eb):
            if fam == "carry":
                if op == "add":
                    c = (x + y) >> 32
                    cl.add("carry_%d" % c)
                else:
                    c = 1 if x >= y else 0
                    cl.add("a_gt_b" if x > y else "a_eq_b" if x == y else "a_lt_b")
                out.append(c)
                continue
            if fam == "addsub_m":
                r = x + y if op == "add" else x - y
                cl.add(("wrap" if r >> bits or r < 0 else "nowrap"))
                if op == "sub" and x == y:
                    cl.add("equal")
                out.append(r & mask)
                continue
            sxv, syv = (sx(x, bits), sx(y, bits)) if signed else (x, y)
            if fam == "addsub_s":
                r = sxv + syv if op == "add" else sxv - syv
                lo, hi = ((-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed
                          else (0, mask))
                v, s = clamp(r, lo, hi)
                if s:
                    sat = True
                    cl.add(s)
                else:
                    cl.add("on_bound" if r in (lo, hi) else "fits")
                out.append(v & mask)
                continue
            if fam == "avg":
                r = (sxv + syv + 1) >> 1
                tot = sxv + syv
                cl.add("round_up" if tot & 1 else "exact")
                if signed and (sxv < 0) != (syv < 0):
                    cl.add("mixed_sign")
                if signed and tot < 0 and tot & 1:
                    cl.add("neg_odd_sum")
                if tot > (mask if not signed else (1 << (bits - 1)) - 1):
                    cl.add("sum_exceeds_width")
                if signed and tot < -(1 << (bits - 1)):
                    cl.add("sum_below_width")
                out.append(r & mask)
                continue
            # max / min
            if x == y:
                cl.add("equal")
            else:
                cl.add("a_gt_b" if sxv > syv else "a_lt_b")
                if (x > y) != (sx(x, bits) > sx(y, bits)):
                    cl.add("signed_unsigned_disagree")
            out.append((max if fam == "max" else min)(sxv, syv) & mask)
        return join(out, 32 if fam == "carry" else bits), sat, cl
    if fam == "mul":
        ea, eb = split(a, bits), split(b, bits)
        idx = range(0 if op == "e" else 1, len(ea), 2)
        out = []
        top = (1 << (bits - 1))
        for i in idx:
            x, y = ea[i], eb[i]
            if signed:
                x, y = sx(x, bits), sx(y, bits)
                if x == -top and y == -top:
                    cl.add("min_x_min")
                elif x < 0 and y < 0:
                    cl.add("neg_x_neg")
                elif (x < 0) != (y < 0) and x and y:
                    cl.add("neg_x_pos")
                elif x and y:
                    cl.add("pos_x_pos")
            else:
                if x == mask and y == mask:
                    cl.add("max_x_max")
                elif x >> (bits - 1) and y >> (bits - 1):
                    cl.add("high_x_high")
                elif x and y:
                    cl.add("other")
            if x == 0 or y == 0:
                cl.add("zero")
            out.append((x * y) & ((1 << (2 * bits)) - 1))
        return join(out, 2 * bits), sat, cl
    # sum across
    wa = split(a, 32)
    wb = [sx(v, 32) for v in split(b, 32)]
    lo, hi = -(1 << 31), (1 << 31) - 1
    out = [0, 0, 0, 0]

    def put(i, r, ulo=None, uhi=None):
        nonlocal sat
        l, h = (lo, hi) if ulo is None else (ulo, uhi)
        v, s = clamp(r, l, h)
        if s:
            sat = True
            cl.add(s)
        else:
            cl.add("fits")
        out[i] = v & 0xFFFFFFFF

    sa = [sx(v, 32) for v in wa]
    if op == "all":
        put(3, sum(sa) + wb[3])
        if lo <= sum(sa) <= hi:
            pass
        else:
            cl.add("partial_sum_exceeds_word")
    elif op == "half":
        put(1, sa[0] + sa[1] + wb[1])
        put(3, sa[2] + sa[3] + wb[3])
        if len({c for c in cl if c != "fits"}) and "fits" in cl:
            cl.add("one_half_saturates")
    else:
        for i in range(4):
            parts = split(wa[i] << 96, bits)[: 32 // bits]
            if signed:
                parts = [sx(p, bits) for p in parts]
                put(i, sum(parts) + wb[i])
            else:
                put(i, sum(parts) + (wb[i] & 0xFFFFFFFF), 0, 0xFFFFFFFF)
    return join(out, 32), sat, cl


def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" not in kv:
            continue
        k, v = kv.split("=", 1)
        if k.startswith("v"):
            d[k] = int(v.replace("_", ""), 16)
        else:
            d[k] = int(v, 16) if v.startswith("0x") else int(v)
    return d


def simulate(asm, inp):
    """-> (final VR dict, list of op events) or None for an unknown word."""
    vr = {k: v for k, v in inp.items() if k.startswith("v")}
    vscr = 0x00010000
    events = []
    for w in asm.split("; "):
        mn, _, ops = w.partition(" ")
        ops = ops.split(", ")
        if mn == "vspltisw":
            imm = int(ops[1]) & 0xFFFFFFFF
            vr[ops[0]] = join([imm] * 4, 32)
        elif mn == "mtvscr":
            vscr = vr.get(ops[0], 0) & 0x00010001
            events.append(("mtvscr", vscr))
        elif mn == "mfvscr":
            vr[ops[0]] = vscr
            events.append(("mfvscr", ops[0]))
        elif mn in TARGETS:
            a, b = vr.get(ops[1], 0), vr.get(ops[2], 0)
            res, sat, cl = compute(mn, a, b)
            satin = vscr & 1
            if sat:
                vscr |= 1
            vr[ops[0]] = res
            events.append(("op", mn, ops[0], cl, satin, vscr & 1, vscr >> 16 & 1, sat))
        else:
            return None
    return vr, events


def classify_case(cls, asm, inp, observed_vrs, tag):
    sim = simulate(asm, inp)
    if sim is None:
        return None
    vr, ev = sim
    # Which op results reach a recorded VR: the last writer of that VR.
    last_writer = {}
    for i, e in enumerate(ev):
        if e[0] == "op":
            last_writer[e[2]] = i
        elif e[0] == "mfvscr":
            last_writer[e[1]] = i
    for i, e in enumerate(ev):
        if e[0] != "op":
            continue
        _, mn, dst, cl, satin, satout, nj, sat = e
        c = cls[mn]
        if last_writer.get(dst) == i and dst in observed_vrs:
            c["cases"] += 1
            c["table:" + tag] += 1
            for k in cl:
                c["el:" + k] += 1
        # VSCR observed after this op with no later saturating op between.
        for j in range(i + 1, len(ev)):
            f = ev[j]
            if f[0] == "op" and is_sat_form(f[1]):
                break
            if f[0] == "mtvscr":
                break
            if f[0] == "mfvscr":
                if last_writer.get(f[1]) == j and f[1] in observed_vrs:
                    c["vscr_seen"] += 1
                    c["vscr:sat_in=%d" % satin] += 1
                    c["vscr:sat_out=%d" % satout] += 1
                    c["vscr:nj=%d" % nj] += 1
                    if satin and not sat:
                        c["vscr:sticky_no_new_sat"] += 1
                    if not satin and sat:
                        c["vscr:set_by_op"] += 1
                    if not satin and not sat:
                        c["vscr:stays_clear"] += 1
                break
    return vr


def map_tables(tables):
    cls = collections.defaultdict(lambda: collections.defaultdict(int))
    skipped = collections.defaultdict(int)
    for t in tables:
        rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
        fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
        assert 0 <= len(fr) - (16 + 128 * len(rows)) <= 8, (t, len(fr), len(rows))
        for i, r in enumerate(rows):
            asm = r[1]
            if not any(w.split(" ")[0] in TARGETS for w in asm.split("; ")):
                continue
            rec = r[4].split(",")
            inp = parse_inputs(r[3])
            vr = classify_case(cls, asm, inp, set(x for x in rec if x.startswith("v")), t)
            if vr is None:
                skipped["other_word:" + t] += 1
                continue
            base = 24 + 128 * i
            run0, run1 = fr[base:base + 64], fr[base + 64:base + 128]
            if run0[:48] != run1[:48]:
                skipped["runs_differ!:" + t] += 1
            off = 0
            for x in rec:
                if x.startswith("v"):
                    got = int.from_bytes(run0[off:off + 16], "big")
                    if got != vr[x]:
                        skipped["RESULT_MISMATCH!:%s:%s" % (t, r[0])] += 1
                    off += 16
                else:
                    off += 8
    return cls, skipped


def map_original(path):
    src = open(path).read()
    tbl = re.search(r"testInts\[\]\s*=\s*\{(.*?)\};", src, re.S).group(1)
    vals = [int(x, 16) for x in re.findall(r"0x[0-9a-fA-F]+", tbl)]
    forms = re.findall(r"vec_(v[a-z0-9]+)\(", src)
    forms = [f for f in forms if f in TARGETS]
    cls = collections.defaultdict(lambda: collections.defaultdict(int))
    for m in forms:
        for x in vals:
            for y in vals:
                a = join([x] * 4, 32)
                b = join([y, y, 0, 0], 32)
                inp = {"v1": a, "v2": b, "v13": 0}
                classify_case(cls, "mtvscr v13; %s v3, v1, v2; mfvscr v4" % m,
                              inp, {"v3", "v4"}, "original")
    return cls


def show(cls):
    for m in TARGETS:
        c = cls.get(m)
        if not c:
            print(m, "NONE")
            continue
        print(m, " ".join("%s=%d" % (k, v) for k, v in sorted(c.items())))


if __name__ == "__main__":
    if sys.argv[1] in ("--original", "--diff", "--emit"):
        # The operand-level modes: opdiff.py's family vecint.
        import opdiff
        opdiff.main(["vecint"] + sys.argv[1:])
    elif sys.argv[1] == "--class-original":
        show(map_original(sys.argv[2]))
    elif sys.argv[1] == "--class-diff":
        # --class-diff <src.cpp> <table> ...: classes the original holds
        # that no table holds. A class map is not closing evidence; the
        # operand-level --diff is.
        o = map_original(sys.argv[2])
        c, sk = map_tables(sys.argv[3:])
        for k, v in sorted(sk.items()):
            print("skipped", k, v)
        n = 0
        for m in TARGETS:
            ok = {k for k in o[m] if not k.startswith("table:")}
            ck = {k for k in c[m] if not k.startswith("table:")}
            miss = sorted(ok - ck)
            if miss:
                n += 1
            print(m, "held=%d" % len(ok & ck), "missing=" + (",".join(miss) or "-"))
        print("forms with a missing class:", n)
    else:
        c, sk = map_tables(sys.argv[1:])
        for k, v in sorted(sk.items()):
            print("skipped", k, v)
        show(c)
