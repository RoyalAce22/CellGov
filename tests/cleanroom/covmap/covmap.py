"""Per-class coverage map of the integer arithmetic record forms and neg in
committed PPU sweeps, read from their console captures.

Usage: covmap.py <table> ...; covmap.py --original|--diff|--emit <src>
runs the operand-level modes of opdiff.py, family arith."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family arith.
    import opdiff
    opdiff.main(["arith"] + sys.argv[1:])
    sys.exit(0)
TABLES = sys.argv[1:]

FORMS = ["add.", "addc.", "adde.", "addic.", "addme.", "addze.", "divd.", "divdu.",
         "divw.", "divwu.", "mulhd.", "mulhdu.", "mulhw.", "mulhwu.", "mullw.", "neg.",
         "subf.", "subfc.", "subfe.", "subfme.", "subfze.", "neg"]
CA_READ = {"adde.", "addme.", "addze.", "subfe.", "subfme.", "subfze."}
CA_WRITE = {"addc.", "adde.", "addic.", "addme.", "addze.", "subfc.", "subfe.", "subfme.", "subfze."}
M64 = (1 << 64) - 1

def parse_inputs(s):
    d = {}
    for kv in s.split(","):
        if "=" in kv:
            k, v = kv.split("=", 1)
            d[k] = int(v, 16) if v.startswith("0x") else int(v)
    return d

cls = collections.defaultdict(lambda: collections.defaultdict(int))
for t in TABLES:
    rows = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")][1:]
    fr = open(ROOT + t + "/ps3/cech20-cex-493/cgov_frame.bin", "rb").read()
    assert 0 <= len(fr) - (16 + 128 * len(rows)) <= 8, (t, len(fr), len(rows))
    for i, r in enumerate(rows):
        asm = r[1]
        m = asm.split(" ")[0]
        if m not in FORMS:
            continue
        inp = parse_inputs(r[3])
        dest = r[4].split(",")[0]
        ops = asm.split(" ", 1)[1].split(", ")
        base = 24 + 128 * i
        run0 = fr[base:base + 64]
        run1 = fr[base + 64:base + 128]
        res, = struct.unpack(">Q", run0[0:8])
        xer, = struct.unpack(">Q", run0[32:40])
        cr, = struct.unpack(">I", run0[40:44])
        c = cls[m]
        c["cases"] += 1
        c["tables:" + t] += 1
        if run0[:48] != run1[:48]:
            c["runs_differ"] += 1
        xin = inp.get("xer", 0)
        crin = inp.get("cr", 0)
        so_in = (xin >> 31) & 1
        ca_in = (xin >> 29) & 1
        c["so_in=%d" % so_in] += 1
        if m in CA_READ:
            c["ca_in=%d" % ca_in] += 1
        if m in CA_WRITE:
            c["ca_out=%d" % ((xer >> 29) & 1)] += 1
        if crin & 0x0FFFFFFF:
            c["cr_other_fields_preset"] += 1
            if (cr & 0x0FFFFFFF) != (crin & 0x0FFFFFFF):
                c["cr_other_changed!"] += 1
        if m != "neg":
            cr0 = cr >> 28
            c["cr0_" + {8: "LT", 4: "GT", 2: "EQ"}.get(cr0 & 0xE, "bad%x" % (cr0 & 0xE))] += 1
            if (cr0 & 1) != so_in:
                c["cr0_so_mismatch!"] += 1
        # result classes
        lo = res & 0xFFFFFFFF
        hi = res >> 32
        if res == 0:
            c["res_zero"] += 1
        if lo == 0 and hi != 0:
            c["res_lo0_hi_nonzero"] += 1
        if (lo >> 31) != (res >> 63):
            c["res_lo_sign_differs"] += 1
        if res == 1 << 63:
            c["res_min"] += 1
        # sources
        srcs = [inp.get(o, 0) for o in ops[1:] if o.startswith("r")]
        if m.startswith("div") and len(srcs) == 2:
            a, b = srcs
            if m.startswith("divw"):
                bl, al = b & 0xFFFFFFFF, a & 0xFFFFFFFF
                if bl == 0:
                    c["div_by_zero"] += 1
                if m == "divw." and al == 0x80000000 and bl == 0xFFFFFFFF:
                    c["div_overflow"] += 1
            else:
                if b == 0:
                    c["div_by_zero"] += 1
                if m == "divd." and a == 1 << 63 and b == M64:
                    c["div_overflow"] += 1
        if m.startswith("neg"):
            a = srcs[0]
            if a == 0:
                c["src_zero"] += 1
            if a == 1 << 63:
                c["src_min"] += 1
            if a == 0x80000000:
                c["src_word_min"] += 1
for m in FORMS:
    c = cls.get(m)
    if not c:
        print(m, "NONE")
        continue
    print(m, " ".join("%s=%d" % (k, v) for k, v in sorted(c.items())))
