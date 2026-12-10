"""Per-class coverage map of the floating-point loads (lfs, lfsu, lfsx,
lfsux, lfd, lfdu, lfdx, lfdux) in committed PPU microtests, read from
their console captures.

Sources (a fixed list):

- case tables with a frame (ppu_fp_loads, ppu_fp_load_offsets_modes): each case's FP load word is
  found in its words. The prelude "addi r4, r10, d" and the postlude
  "subf r4, r10, r4" are modelled with the buffer at 0, so EA and the
  update form's RA writeback are buffer offsets;
- the ppu_may_trap family: one capture per row, under
  ps3/<profile>/ppu_may_trap_<row>/; a row whose run ended is tallied
  as ended at its EA;
- ppu_may_trap_lfd_page: a C probe of lfd 4 bytes below a 64 KiB page.

For each completed case the decoder recomputes the target FPR from the
bytes at EA (a single converted to double by the architected rule:
rebias a normal, normalise a denormal, keep zero, infinity and NaN with
the fraction shifted and the quiet bit as loaded; a double copied bit
for bit), RA = EA for the update forms, CR and XER equal to their
inputs, and FPSCR equal to what the driver's mtfsf left (settled()).
It prints the datum class, address form, EA alignment and entry FPSCR
of each form.

Usage: python covmap_fpload.py [-v]
       covmap_fpload.py --original|--diff|--emit <src> runs the
       operand-level modes of opdiff.py, family fpload."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family fpload.
    import opdiff
    opdiff.main(["fpload"] + sys.argv[1:])
    sys.exit(0)
PROFILE = "cech20-cex-493"
M64 = (1 << 64) - 1
VERBOSE = "-v" in sys.argv

D_FORMS = {48: ("lfs", 4, False), 49: ("lfsu", 4, True), 50: ("lfd", 8, False),
           51: ("lfdu", 8, True)}
X_FORMS = {535: ("lfsx", 4, False), 567: ("lfsux", 4, True), 599: ("lfdx", 8, False),
           631: ("lfdux", 8, True)}


def sx16(v):
    return v - 0x10000 if v & 0x8000 else v


def decode(w):
    """(name, size, update, frt, ra, d or None, rb or None) or None."""
    op = w >> 26
    frt, ra = (w >> 21) & 31, (w >> 16) & 31
    if op in D_FORMS:
        n, s, u = D_FORMS[op]
        return n, s, u, frt, ra, sx16(w & 0xFFFF), None
    if op == 31 and ((w >> 1) & 0x3FF) in X_FORMS:
        n, s, u = X_FORMS[(w >> 1) & 0x3FF]
        return n, s, u, frt, ra, None, (w >> 11) & 31
    return None


def s2d(w):
    s, e, f = w >> 31, (w >> 23) & 0xFF, w & 0x7FFFFF
    if e == 0xFF:
        return s << 63 | 0x7FF << 52 | f << 29
    if e == 0 and f == 0:
        return s << 63
    if e == 0:
        x = -126
        while not f & 0x800000:
            f <<= 1
            x -= 1
        f &= 0x7FFFFF
        return s << 63 | (x + 1023) << 52 | f << 29
    return s << 63 | (e - 127 + 1023) << 52 | f << 29


def cls_single(w):
    s = "-" if w >> 31 else "+"
    e, f = (w >> 23) & 0xFF, w & 0x7FFFFF
    if e == 0xFF:
        return s + ("inf" if not f else ("qnan" if f >> 22 else "snan"))
    if e == 0:
        return s + ("zero" if not f else "den")
    return s + "norm"


def cls_double(b):
    s = "-" if b >> 63 else "+"
    e, f = (b >> 52) & 0x7FF, b & ((1 << 52) - 1)
    if e == 0x7FF:
        return s + ("inf" if not f else ("qnan" if f >> 51 else "snan"))
    if e == 0:
        return s + ("zero" if not f else "den")
    return s + "norm"


def B(n):
    return 1 << (31 - n)


FEX, VX, OX, UX, ZX, XX = B(1), B(2), B(3), B(4), B(5), B(6)
VX_ALL = sum(B(n) for n in range(7, 13)) | B(21) | B(22) | B(23)
VE, OE, UE, ZE, XE, NI, R20 = B(24), B(25), B(26), B(27), B(28), B(29), B(20)


def settled(f):
    """The FPSCR the driver's mtfsf leaves: on this console no write keeps
    NI or bit 20 (the ppu_fpscr_ni_write capture), and VX and FEX are the
    hardware's summaries."""
    f &= ~(NI | R20 | VX | FEX) & 0xFFFFFFFF
    if f & VX_ALL:
        f |= VX
    if (f & VX and f & VE) or (f & OX and f & OE) or (f & UX and f & UE) or \
            (f & ZX and f & ZE) or (f & XX and f & XE):
        f |= FEX
    return f


cls = collections.defaultdict(lambda: collections.defaultdict(int))
skipped = collections.defaultdict(int)


def model(words, inp, mem):
    """Run the words with r10 = 0. Returns (load decode, ea, regs) or None."""
    g = collections.defaultdict(int)
    for k, v in inp.items():
        if isinstance(v, int) and k[0] == "r" and k[1:].isdigit():
            g[int(k[1:])] = v & M64
    g[10] = 0
    load = None
    ea = None
    for w in words:
        dl = decode(w)
        op = w >> 26
        if dl:
            n, s, u, frt, ra, d, rb = dl
            base = 0 if ra == 0 and not u else g[ra]
            ea = (base + (d if d is not None else g[rb])) & M64
            if u:
                g[ra] = ea
            load = dl
        elif op == 14:  # addi
            rt, ra = (w >> 21) & 31, (w >> 16) & 31
            g[rt] = ((0 if ra == 0 else g[ra]) + sx16(w & 0xFFFF)) & M64
        elif op == 31 and ((w >> 1) & 0x1FF) == 40:  # subf
            rt, ra, rb = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
            g[rt] = (g[rb] - g[ra]) & M64
        else:
            return None
    return load, ea, g


def addr_form(dl, words, inp):
    n, s, u, frt, ra, d, rb = dl
    if d is not None:
        return "disp_" + ("0" if d == 0 else ("pos" if d > 0 else "neg"))
    if ra == 0:
        return "indexed_ra0"
    v = inp.get("r%d" % rb, 0)
    v = v - (1 << 64) if isinstance(v, int) and v >> 63 else v
    return "indexed_rb_" + ("0" if v == 0 else ("pos" if v > 0 else "neg"))


def judge_case(src, row, words, inp, rec, run0, run1):
    found = [decode(w) for w in words]
    if not any(found):
        return
    m = model(words, inp, None)
    if m is None:
        skipped["unmodelled_words:" + src] += 1
        return
    dl, ea, g = m
    n, size, u, frt, ra, d, rb = dl
    c = cls[n]
    c["cases"] += 1
    c["source:" + src] += 1
    mem = inp["_mem"]
    raw = mem[ea:ea + size]
    if len(raw) != size:
        skipped["ea_outside_buffer:" + src] += 1
        return
    if size == 4:
        w, = struct.unpack(">I", raw)
        want = s2d(w)
        c["datum=" + cls_single(w)] += 1
    else:
        want, = struct.unpack(">Q", raw)
        c["datum=" + cls_double(want)] += 1
    c["addr=" + addr_form(dl, words, inp)] += 1
    c["ea_mod8=%d" % (ea % 8)] += 1
    raw_in = inp.get("fpscr", 0) & 0xFFFFFFFF
    fin = settled(raw_in)
    c["fpscr_in=" + ("0" if raw_in == 0 else "nonzero")] += 1
    if raw_in & NI:
        c["fpscr_in_NI_requested"] += 1
    why = []
    if run0[:56] != run1[:56]:
        why.append("runs_differ")
    slot = rec.index("f%d" % frt)
    got, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
    if got != want:
        why.append("fpr(got %016x want %016x)" % (got, want))
    if u:
        if "r%d" % ra in rec:
            s2 = rec.index("r%d" % ra)
            gr, = struct.unpack(">Q", run0[8 * s2:8 * s2 + 8])
            if gr != g[ra]:
                why.append("ra(got %x want %x)" % (gr, g[ra]))
            c["update_ra_writeback_checked"] += 1
        else:
            c["update_ra_not_recorded"] += 1
    xer, = struct.unpack(">Q", run0[32:40])
    cr, = struct.unpack(">I", run0[40:44])
    fp, = struct.unpack(">I", run0[52:56])
    if fp != fin:
        why.append("fpscr(got %08x in %08x)" % (fp, fin))
    if "cr" in inp and cr != inp["cr"] & 0xFFFFFFFF:
        why.append("cr_changed")
    if "xer" in inp and (xer & 0xFFFFFFFF) != inp["xer"] & 0xFFFFFFFF:
        why.append("xer_changed")
    c["fpscr_unchanged" if fp == fin else "fpscr_changed"] += 1
    if why:
        c["MISMATCH!:" + why[0].split("(")[0]] += 1
        if VERBOSE:
            print("  %s %s %s: %s" % (n, src, row, "; ".join(why)))


def rows_of(t):
    lines = [l.rstrip("\n").split("\t") for l in open(ROOT + t + "/cases.tsv")]
    hdr = lines[0]
    return [dict(zip(hdr, r)) for r in lines[1:] if len(r) >= 5]


def inputs_of(r):
    inp = {}
    for kv in r["inputs"].split(","):
        if "=" not in kv:
            continue
        k, v = kv.split("=", 1)
        if k == "mem":
            inp["_mem"] = bytes.fromhex(v[2:])
        else:
            inp[k] = int(v, 16) if v.startswith("0x") else int(v)
    inp.setdefault("_mem", b"")
    return inp


# Case tables with one frame.
for t in ["ppu_fp_loads", "ppu_fp_load_offsets_modes"]:
    rows = rows_of(t)
    fr = open(ROOT + t + "/ps3/%s/cgov_frame.bin" % PROFILE, "rb").read()
    if not 0 <= len(fr) - (16 + 128 * len(rows)) <= 8:
        skipped["not_case_table:" + t] += 1
        continue
    for i, r in enumerate(rows):
        words = [int(x, 16) for x in r["words"].split(",") if x]
        base = 24 + 128 * i
        judge_case(t, r["id"], words, inputs_of(r), r["record"].split(","),
                   fr[base:base + 64], fr[base + 64:base + 128])

# The may-trap family: one capture per row.
for r in rows_of("ppu_may_trap"):
    words = [int(x, 16) for x in r["words"].split(",") if x]
    if not any(decode(w) for w in words):
        continue
    name = "ppu_may_trap_" + r["id"]
    fr = open(ROOT + "ppu_may_trap/ps3/%s/%s/cgov_frame.bin" % (PROFILE, name), "rb").read()
    head = struct.unpack(">4I", fr[8:24])
    dl, ea, _ = model(words, inputs_of(r), None)
    c = cls[dl[0]]
    c["cases"] += 1
    c["source:ppu_may_trap"] += 1
    c["ea_mod4=%d" % (ea % 4)] += 1
    if head[0] == 0x50524F47:
        c["byte_misaligned_run_ended"] += 1
    else:
        c["MISMATCH!:misaligned_completed"] += 1

# The lfd page-crossing probe.
fr = open(ROOT + "ppu_may_trap_lfd_page/ps3/%s/cgov_frame.bin" % PROFILE, "rb").read()[8:]
w = struct.unpack(">16I", fr[:64])
c = cls["lfd"]
c["source:ppu_may_trap_lfd_page"] += 1
ea = w[2]
win = b"".join(struct.pack(">I", x) for x in w[8:16])
off = (ea - (((ea + 4) & ~0xFFFF) - 16)) & 0xFFFFFFFF
want, = struct.unpack(">Q", win[off:off + 8])
got = (w[4] << 32) | w[5]
c["page_cross_ea_mod8=%d" % (ea % 8)] += 1
c["page_cross_completed" if w[0] == 0x414C474E else "MISMATCH!:page_cross_ended"] += 1
if got != want:
    c["MISMATCH!:page_cross_fpr"] += 1

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-40s %d" % (k, cls[f][k]))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
