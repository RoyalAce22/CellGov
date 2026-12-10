/* Record packing for spu_insert_control_forms.
 *
 * One record size serves every stage: the SPU record buffer's stride,
 * each DMA part, the PPU result buffer, the CGOV payload and the
 * manifest's result region. Every constant here is the single source of
 * all five, so spu/main.c, ppu/main.c and host_check.c include this
 * file and none of them writes a size of its own.
 *
 * Payload layout, big-endian words throughout:
 *
 *   [0 .. CGOV_HEADER_BYTES)                 the PPU header
 *   [CGOV_HEADER_BYTES + i * CGOV_REC_BYTES) record of case i, i < CGOV_CASES
 *
 * One record, CGOV_REC_WORDS words:
 *
 *   w0       the 32-bit instruction word that ran, read back from the
 *            local store at the address of the instruction itself
 *   w1       the case ordinal, 0 .. CGOV_CASES-1
 *   w2, w3   zero
 *   w4..w7   the whole RA input, all four slots
 *   w8..w11  the whole RB input for an x-form case; zero for a d-form
 *            case, which reads no RB
 *   w12..w15 the whole 128-bit result in RT
 *
 * No form under test reads RT. Every case still loads RT with the
 * poison CGOV_POISON before its instruction, so a slot a form fails to
 * write shows as poison in the result; the poison is a constant of the
 * test, not an input, so it is not recorded per case.
 *
 * The header, CGOV_HEADER_WORDS words:
 *
 *   h0      the first PPU step that failed, 0 when none did
 *   h1      that step's return code
 *   h2      CGOV_CASES
 *   h3      CGOV_REC_BYTES
 *   h4      CGOV_HEADER_BYTES
 *   h5      CGOV_PAYLOAD_BYTES
 *   h6..h12 the return code of PPU steps 1 to 7, in order
 *   h13     the thread group's exit cause from the join
 *   h14     the thread group's exit status from the join
 *   h15..   zero
 *
 * The SPU writes only the record area, in parts of CGOV_PART_RECORDS
 * records (CGOV_PART_BYTES bytes, a legal MFC transfer), so the records
 * never have to fit in the local store at once. The PPU writes only the
 * header, after the join, and leaves every byte the SPU did not write at
 * the poison 0xEE it filled the buffer with.
 */

#ifndef CGOV_INSERT_CTL_PACK_H
#define CGOV_INSERT_CTL_PACK_H

#define CGOV_REC_WORDS     16
#define CGOV_REC_BYTES     (CGOV_REC_WORDS * 4)

/* 1024 d-form I7 sweep + 400 d-form RA sweep + 32 d-form wrap
 * + 36 d-form unaligned + 1024 x-form pair sweep + 32 x-form high bit
 * and carry + 36 x-form unaligned. spu/main.c builds exactly these, in
 * this order. */
#define CGOV_CASES         2584

#define CGOV_PART_RECORDS  256
#define CGOV_PART_WORDS    (CGOV_PART_RECORDS * CGOV_REC_WORDS)
#define CGOV_PART_BYTES    (CGOV_PART_RECORDS * CGOV_REC_BYTES)

#define CGOV_HEADER_WORDS  32
#define CGOV_HEADER_BYTES  (CGOV_HEADER_WORDS * 4)

#define CGOV_PAYLOAD_BYTES (CGOV_HEADER_BYTES + CGOV_CASES * CGOV_REC_BYTES)

/* Header word indices. */
#define CGOV_H_FAIL_STEP   0
#define CGOV_H_FAIL_RC     1
#define CGOV_H_CASES       2
#define CGOV_H_REC_BYTES   3
#define CGOV_H_HDR_BYTES   4
#define CGOV_H_PAYLOAD     5
#define CGOV_H_STEP_RC     6   /* 7 words, steps 1 to 7 */
#define CGOV_H_CAUSE       13
#define CGOV_H_STATUS      14

typedef struct {
    unsigned int w[CGOV_REC_WORDS];
} cgov_rec __attribute__((aligned(16)));

#endif /* CGOV_INSERT_CTL_PACK_H */

/* The packer itself, which needs CGOV_PACK_FLUSH. A program that wants
 * the sizes alone includes this file without CGOV_PACK_IMPL, and may
 * include it again with CGOV_PACK_IMPL once its flush is in scope. */
#if defined(CGOV_PACK_IMPL) && !defined(CGOV_INSERT_CTL_PACK_DONE)
#define CGOV_INSERT_CTL_PACK_DONE

/* The includer defines CGOV_PACK_FLUSH(words, part, nrecords): it moves
 * nrecords records from the word buffer to the payload at
 * CGOV_HEADER_BYTES + part * CGOV_PART_BYTES. The SPU program DMAs
 * them; host_check.c copies them into a host image of the payload. */
#ifndef CGOV_PACK_FLUSH
#error "define CGOV_PACK_FLUSH before including pack.h with CGOV_PACK_IMPL"
#endif

struct cgov_packer {
    unsigned int buf[CGOV_PART_WORDS] __attribute__((aligned(128)));
    unsigned int in_part;   /* records in buf */
    unsigned int part;      /* parts already flushed */
    unsigned int total;     /* records packed so far */
};

/* Appends one record, and flushes the part once it is full. */
static void cgov_pack(struct cgov_packer *p, const cgov_rec *r)
{
    unsigned int *dst = (unsigned int *)__builtin_assume_aligned(
        p->buf + p->in_part * CGOV_REC_WORDS, 16);
    unsigned int j;

    for (j = 0; j < CGOV_REC_WORDS; j++)
        dst[j] = r->w[j];
    p->in_part++;
    p->total++;
    if (p->in_part == CGOV_PART_RECORDS) {
        CGOV_PACK_FLUSH(p->buf, p->part, p->in_part);
        p->part++;
        p->in_part = 0;
    }
}

/* Flushes the last, short part. */
static void cgov_pack_end(struct cgov_packer *p)
{
    if (p->in_part != 0) {
        CGOV_PACK_FLUSH(p->buf, p->part, p->in_part);
        p->part++;
        p->in_part = 0;
    }
}

#endif /* CGOV_PACK_IMPL */
