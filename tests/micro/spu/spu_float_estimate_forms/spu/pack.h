/* The record packer of this microtest's SPU program.
 *
 * Portable C: no SPU intrinsic and no DMA of its own. The SPU program
 * includes it, and so does the host packing check, so the record
 * stride, the ring and the sizes of the parts that leave the local
 * store are one piece of code in both.
 *
 * One record is five quadwords, CGF_REC_BYTES = 80 bytes:
 *
 *   [0] the 32-bit instruction word that ran, the case index, the tag
 *       (form id << 16 | behaviour class), 0
 *   [1] RA        the first input quadword
 *   [2] RB        the second input quadword, zero when the form has none
 *   [3] RC        the third input quadword, or the RT input of a form
 *                 that reads RT, zero when the form has neither
 *   [4] RT        the whole 128-bit result
 *
 * Record i lands at CGF_HEADER_BYTES + i * CGF_REC_BYTES of the result
 * buffer, so one stride serves the ring, each DMA part, the PPU buffer,
 * the payload and the manifest's region. The ring holds CGF_RING_RECS
 * records, 10240 bytes, which is one DMA part: it goes out whenever it
 * fills and once more at the end, so no record is overwritten before it
 * leaves, none is cut short, and none lands outside its own place.
 */

#ifndef CGF_PACK_H
#define CGF_PACK_H

#define CGF_REC_WORDS 20
#define CGF_REC_BYTES 80
#define CGF_RING_RECS 128
#define CGF_HEADER_BYTES 128

/* One quadword of operands or results, as four big-endian words. */
typedef struct { unsigned int w[4]; } __attribute__((aligned(16))) cgq;

static cgq cgf_ring[CGF_RING_RECS * 5];
static unsigned int cgf_n;

/* Defined by the includer: move the nrec records that start at record
 * index first out of the ring. first is always a multiple of
 * CGF_RING_RECS, so the part always starts at the base of the ring. */
static void cgf_ring_flush(unsigned int first, unsigned int nrec);

static void cgf_pack(unsigned int instr, unsigned int tag,
                     cgq a, cgq b, cgq c, cgq r)
{
    cgq *p = cgf_ring + (cgf_n % CGF_RING_RECS) * 5;
    cgq h;

    h.w[0] = instr;
    h.w[1] = cgf_n;
    h.w[2] = tag;
    h.w[3] = 0;
    p[0] = h;
    p[1] = a;
    p[2] = b;
    p[3] = c;
    p[4] = r;
    cgf_n++;
    if (cgf_n % CGF_RING_RECS == 0)
        cgf_ring_flush(cgf_n - CGF_RING_RECS, CGF_RING_RECS);
}

/* The last part: the records the ring still holds. */
static void cgf_pack_end(void)
{
    unsigned int rem = cgf_n % CGF_RING_RECS;

    if (rem != 0)
        cgf_ring_flush(cgf_n - rem, rem);
}

#endif /* CGF_PACK_H */
