"""Per-class coverage map of the floating-point stores (stfs, stfsu,
stfsx, stfsux, stfd, stfdu, stfdx, stfdux, stfiwx) in committed PPU
microtests, read from their console captures.

Sources (a fixed list):

- case tables with a frame (ppu_fp_stores, ppu_float_edges,
  ppu_reference_vectors, and any table named on the command line with
  --table): each case's FP store word is found in its words. The
  prelude "addi r4, r10, d" and the postlude "subf r4, r10, r4" are
  modelled with the buffer at 0, so EA and the update form's RA
  writeback are buffer offsets;
- the ppu_may_trap family: one capture per row, under
  ps3/<profile>/ppu_may_trap_<row>/; a row whose run ended is tallied
  as ended at its EA;
- ppu_stfs_select: a C probe, lfd then stfs of 12 doubles;
- ppu_may_trap_stfd_page: a C probe of stfd 4 bytes below a 64 KiB page.

For each completed case the decoder recomputes the 256-byte buffer
after the store (stfs by the architected selection or denormalization
of [PPC-Book1 p:106]; stfd a bit copy; stfiwx the low word), checks
every recorded memory slot, RA = EA for the update forms, CR and XER
equal to their inputs, and FPSCR equal to what the driver's mtfsf left
(settled()). An stfs operand whose exponent is below the denormalizing
range has an undefined result; the decoder tallies the word the console
stored and checks nothing else of it. It prints the operand class,
address form, EA alignment and entry FPSCR of each form.

Usage: python covmap_fpstore.py [-v] [--table <id>]...
       covmap_fpstore.py --original|--diff|--emit <src> runs the
       operand-level modes of opdiff.py, family fpstore."""
import struct, sys, collections

from opdiff import PPU_DIR as ROOT  # tests/micro/ppu/ of this checkout

if len(sys.argv) > 1 and sys.argv[1] in ("--original", "--diff", "--emit"):
    # The operand-level modes: opdiff.py's family fpstore.
    import opdiff
    opdiff.main(["fpstore"] + sys.argv[1:])
    sys.exit(0)
PROFILE = "cech20-cex-493"
M64 = (1 << 64) - 1
MEM_BYTES = 256
VERBOSE = "-v" in sys.argv
EXTRA = [sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == "--table"]

D_FORMS = {52: ("stfs", 4, False), 53: ("stfsu", 4, True), 54: ("stfd", 8, False),
           55: ("stfdu", 8, True)}
X_FORMS = {663: ("stfsx", 4, False), 695: ("stfsux", 4, True), 727: ("stfdx", 8, False),
           759: ("stfdux", 8, True), 983: ("stfiwx", 4, False)}


def sx16(v):
    return v - 0x10000 if v & 0x8000 else v


def decode(w):
    """(name, size, update, frs, ra, d or None, rb or None) or None."""
    op = w >> 26
    frs, ra = (w >> 21) & 31, (w >> 16) & 31
    if op in D_FORMS:
        n, s, u = D_FORMS[op]
        return n, s, u, frs, ra, sx16(w & 0xFFFF), None
    if op == 31 and ((w >> 1) & 0x3FF) in X_FORMS:
        n, s, u = X_FORMS[(w >> 1) & 0x3FF]
        return n, s, u, frs, ra, None, (w >> 11) & 31
    return None


def d2s(b):
    """The word stfs stores for the doubleword b, or None when the book
    leaves it undefined (exponent below 874 and b not a zero)."""
    e = (b >> 52) & 0x7FF
    if e > 896 or (b & ((1 << 63) - 1)) == 0:
        return ((b >> 62) & 3) << 30 | (b >> 29) & 0x3FFFFFFF
    if 874 <= e <= 896:
        sign = b >> 63
        exp = e - 1023
        frac = (1 << 52) | (b & ((1 << 52) - 1))
        while exp < -126:
            frac >>= 1
            exp += 1
        return sign << 31 | (frac >> 29) & 0x7FFFFF
    return None


def cls_double(b):
    s = "-" if b >> 63 else "+"
    e, f = (b >> 52) & 0x7FF, b & ((1 << 52) - 1)
    if e == 0x7FF:
        if not f:
            return s + "inf"
        k = "qnan" if f >> 51 else "snan"
        hi, lo = f >> 29, f & ((1 << 29) - 1)
        if k == "snan" and not hi:
            return s + "snan_payload_low_only"
        return s + k + ("_low_bits" if lo else "_no_low_bits")
    if e == 0:
        return s + ("zero" if not f else "dden_undef")
    if e > 1150:
        return s + "above_single_range"
    if e > 896:
        return s + ("norm_truncates" if b & ((1 << 29) - 1) else "norm_exact")
    if e >= 874:
        lost = 897 - e + 29  # fraction bits shifted out by the denormalization
        return s + ("den_truncates" if b & ((1 << lost) - 1) else "den_exact") + \
            ("_e896" if e == 896 else "_e874" if e == 874 else "")
    return s + "below_den_undef"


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


def fpscr_kind(f):
    if f == 0:
        return "0"
    k = []
    if f & 3:
        k.append("rn%d" % (f & 3))
    if f & (VE | OE | UE | ZE | XE):
        k.append("enables")
    if f & (VX_ALL | OX | UX | ZX | XX | B(0)):
        k.append("sticky")
    if f & NI:
        k.append("NI")
    return "+".join(k) or "other"


cls = collections.defaultdict(lambda: collections.defaultdict(int))
skipped = collections.defaultdict(int)


def model(words, inp):
    """Run the words with r10 = 0 and the buffer from inp. Returns
    (store decode, ea, regs, buffer, word stored or None) or None."""
    g = collections.defaultdict(int)
    fr = {}
    for k, v in inp.items():
        if isinstance(v, int) and k[0] == "r" and k[1:].isdigit():
            g[int(k[1:])] = v & M64
        if isinstance(v, int) and k[0] == "f" and k[1:].isdigit():
            fr[int(k[1:])] = v & M64
    g[10] = 0
    buf = bytearray(inp["_mem"].ljust(MEM_BYTES, b"\0"))
    st = ea = None
    stored = "n/a"
    for w in words:
        dl = decode(w)
        op = w >> 26
        if dl:
            n, s, u, frs, ra, d, rb = dl
            base = 0 if ra == 0 and not u else g[ra]
            ea = (base + (d if d is not None else g[rb])) & M64
            if u:
                g[ra] = ea
            b = fr.get(frs, 0)
            if n.startswith("stfd"):
                data = struct.pack(">Q", b)
            elif n == "stfiwx":
                data = struct.pack(">I", b & 0xFFFFFFFF)
            else:
                stored = d2s(b)
                data = None if stored is None else struct.pack(">I", stored)
            if ea + s > MEM_BYTES:
                return None
            if data is not None:
                buf[ea:ea + s] = data
            st = dl
        elif op == 14:  # addi
            rt, ra = (w >> 21) & 31, (w >> 16) & 31
            g[rt] = ((0 if ra == 0 else g[ra]) + sx16(w & 0xFFFF)) & M64
        elif op == 31 and ((w >> 1) & 0x1FF) == 40:  # subf
            rt, ra, rb = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
            g[rt] = (g[rb] - g[ra]) & M64
        else:
            return None
    return st, ea, g, buf, stored, fr


def addr_form(dl, inp):
    n, s, u, frs, ra, d, rb = dl
    if d is not None:
        return "disp_" + ("0" if d == 0 else ("pos" if d > 0 else "neg"))
    if ra == 0:
        return "indexed_ra0"
    v = inp.get("r%d" % rb, 0)
    v = v - (1 << 64) if isinstance(v, int) and v >> 63 else v
    return "indexed_rb_" + ("0" if v == 0 else ("pos" if v > 0 else "neg"))


def judge_case(src, row, words, inp, rec, run0, run1):
    if not any(decode(w) for w in words):
        return
    m = model(words, inp)
    if m is None:
        skipped["unmodelled_or_outside_buffer:" + src] += 1
        return
    dl, ea, g, buf, stored, fr = m
    n, size, u, frs, ra, d, rb = dl
    c = cls[n]
    c["cases"] += 1
    c["source:" + src] += 1
    b = fr.get(frs, 0)
    c["operand=" + cls_double(b)] += 1
    c["addr=" + addr_form(dl, inp)] += 1
    c["ea_mod16=%d" % (ea % 16)] += 1
    if ea // 128 != (ea + size - 1) // 128:
        c["crosses_128B_block"] += 1
    raw_in = inp.get("fpscr", 0) & 0xFFFFFFFF
    fin = settled(raw_in)
    c["fpscr_in=" + fpscr_kind(raw_in)] += 1
    why = []
    if run0[:56] != run1[:56]:
        why.append("runs_differ")
    checked = 0
    for slot, r in enumerate(rec):
        got, = struct.unpack(">Q", run0[8 * slot:8 * slot + 8])
        if r.startswith("m"):
            off = int(r[1:])
            lo, hi = off, off + 8
            if stored is None and lo < ea + size and ea < hi:
                # Undefined word: check only the bytes outside the store.
                gb = struct.pack(">Q", got)
                for k in range(8):
                    if not ea <= off + k < ea + size and gb[k] != buf[off + k]:
                        why.append("mem_outside_store(%s)" % r)
                c["undefined_word_stored=%08x" % struct.unpack(">I", gb[ea - off:ea - off + 4])[0]
                  if 0 <= ea - off <= 4 else "undefined_word_split"] += 1
                continue
            want, = struct.unpack(">Q", bytes(buf[lo:hi]))
            if got != want:
                why.append("mem %s (got %016x want %016x)" % (r, got, want))
            if lo < ea + size and ea < hi:
                checked += 1
        elif r == "r%d" % ra and u:
            if got != g[ra]:
                why.append("ra(got %x want %x)" % (got, g[ra]))
            c["update_ra_writeback_checked"] += 1
    if checked == 0 and stored is not None:
        c["store_not_recorded"] += 1
    if u and "r%d" % ra not in rec:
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
for t in ["ppu_fp_stores", "ppu_float_edges", "ppu_reference_vectors"] + EXTRA:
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
    dl, ea = model(words, inputs_of(r))[:2]
    c = cls[dl[0]]
    c["cases"] += 1
    c["source:ppu_may_trap"] += 1
    c["ea_mod4=%d" % (ea % 4)] += 1
    if head[0] == 0x50524F47:
        c["byte_misaligned_run_ended"] += 1
    else:
        c["MISMATCH!:misaligned_completed"] += 1

# ppu_stfs_select: payload words 2..13 are the words stfs stored.
OPERANDS = [0x7E37E43C8800759C, 0xFE37E43C8800759C, 0x7FEFFFFFFFFFFFFF,
            0x3FF0000030000000, 0x3FF000003FFFFFFF, 0x380FFFFFFFFFFFFF,
            0x375FFFFFFFFFFFFF, 0x36AFFFFFFFFFFFFF, 0xB70FFFFFFFFFFFFF,
            0x369FFFFFFFFFFFFF, 0x0000000000000001, 0x8010000000000000]
fr = open(ROOT + "ppu_stfs_select/ps3/%s/cgov_frame.bin" % PROFILE, "rb").read()[8:]
w = struct.unpack(">14I", fr[:56])
c = cls["stfs"]
for i, b in enumerate(OPERANDS):
    c["cases"] += 1
    c["source:ppu_stfs_select"] += 1
    c["operand=" + cls_double(b)] += 1
    want = d2s(b)
    if want is None:
        c["undefined_word_stored=%08x" % w[2 + i]] += 1
    elif w[2 + i] != want:
        c["MISMATCH!:stfs_select"] += 1
        if VERBOSE:
            print("  stfs ppu_stfs_select %d: got %08x want %08x" % (i, w[2 + i], want))
if w[0]:
    c["MISMATCH!:stfs_select_step_failed"] += 1

# The stfd page-crossing probe: pi at window + 12, the window 16 bytes below a page.
fr = open(ROOT + "ppu_may_trap_stfd_page/ps3/%s/cgov_frame.bin" % PROFILE, "rb").read()[8:]
w = struct.unpack(">16I", fr[:64])
c = cls["stfd"]
c["source:ppu_may_trap_stfd_page"] += 1
c["page_cross_ea_mod8=%d" % (w[2] % 8)] += 1
c["page_cross_completed" if w[0] == 0x414C474E else "MISMATCH!:page_cross_ended"] += 1
win = b"".join(struct.pack(">I", x) for x in w[8:16])
want = bytes(range(0x10, 0x1C)) + struct.pack(">Q", 0x400921FB54442D18) + bytes(range(0x24, 0x30))
if win != want:
    c["MISMATCH!:page_cross_bytes"] += 1

for f in sorted(cls):
    print(f)
    for k in sorted(cls[f]):
        print("   %-40s %d" % (k, cls[f][k]))
for k in sorted(skipped):
    print("skipped", k, skipped[k])
