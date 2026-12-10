/* The per-case record of spu_int_multiply_forms, and the recorder that fills
 * the result buffer with it.
 *
 * One definition serves every side of the result frame: spu/main.c
 * strides its record buffer by sizeof(cgov_record) and sizes and places
 * each DMA part in those units, ppu/main.c sizes the result buffer with
 * CGOV_RESULT_BYTES, the payload's bytes-per-record word is
 * CGOV_RECORD_BYTES, and manifest.toml's result region is the same
 * CGOV_RESULT_BYTES. Because a record is a struct, the quadwords one
 * case writes cannot outgrow the stride that steps over them.
 *
 * spu/record_check.c is a host run of the recorder below over the whole
 * case table; it compares every record that reaches the result buffer,
 * the result quadword included, with what the recorder was handed.
 */

#ifndef CGOV_RECORD_H
#define CGOV_RECORD_H

/* One operand or result quadword. Aligned, so the compiler moves one
 * with a single lqd/stqd pair. */
typedef struct {
    unsigned int w[4];
} __attribute__((aligned(16))) cgq;

/* One case's record: the 32-bit instruction word that ran and three
 * zero words, the four input quadwords, and the whole 128-bit result. */
typedef struct {
    cgq word;
    cgq ra;
    cgq rb;
    cgq rc;
    cgq rt;
    cgq result;
} cgov_record;

#define CGOV_RECORD_BYTES ((unsigned int)sizeof(cgov_record))    /* 96 */
#define CGOV_HEADER_BYTES 64u
#define CGOV_COUNT_OFFSET 48u
#define CGOV_RESULT_BYTES(cases) \
    (CGOV_HEADER_BYTES + CGOV_RECORD_BYTES * (unsigned int)(cases))

/* Records per DMA part. One MFC transfer moves 16 bytes, or a multiple
 * of 16 bytes up to 16 KB, between quadword-aligned addresses
 * [CBEA p:80]; 160 records are 15360 bytes. The record buffer holds one
 * part, so the whole result never has to fit in the 256 KB local store
 * [Gschwind2006 p:20]. */
#define CGOV_PART_RECORDS 160u
#define CGOV_PART_BYTES   (CGOV_PART_RECORDS * CGOV_RECORD_BYTES)

_Static_assert(sizeof(cgov_record) == 6 * sizeof(cgq),
               "a record is the instruction word, four inputs and the result");
_Static_assert(CGOV_PART_BYTES % 16u == 0u && CGOV_PART_BYTES <= 16384u,
               "a DMA part is a multiple of 16 bytes and at most 16 KB");

/* The recorder fills one part in the local store and hands each full
 * part to put, which moves it to ea_base + the part's offset in main
 * storage. A record is never split across parts. */
typedef struct {
    cgov_record *part;         /* CGOV_PART_RECORDS records of local store */
    unsigned int held;         /* records in part, not yet moved out */
    unsigned int kept;         /* records moved out or held */
    unsigned int capacity;     /* records the main-storage buffer holds */
    unsigned int ea_base;      /* EA of the first record */
    void (*put)(const void *ls, unsigned int ea, unsigned int bytes);
} cgov_recorder;

/* Move the records held in the part buffer to main storage. */
static void __attribute__((unused)) cgov_record_flush(cgov_recorder *r)
{
    if (r->held != 0u) {
        r->put(r->part,
               r->ea_base + (r->kept - r->held) * CGOV_RECORD_BYTES,
               r->held * CGOV_RECORD_BYTES);
        r->held = 0u;
    }
}

/* Append one case's record: the instruction word, the four input
 * quadwords in[0] to in[3], and the result. */
static void __attribute__((unused)) cgov_record_case(cgov_recorder *r,
                                                     unsigned int word,
                                                     const cgq in[4],
                                                     const cgq *result)
{
    cgov_record *d;

    if (r->kept >= r->capacity)        /* never write past the result buffer */
        return;
    d = &r->part[r->held];
    d->word.w[0] = word;
    d->word.w[1] = 0u;
    d->word.w[2] = 0u;
    d->word.w[3] = 0u;
    d->ra = in[0];
    d->rb = in[1];
    d->rc = in[2];
    d->rt = in[3];
    d->result = *result;
    r->held++;
    r->kept++;
    if (r->held == CGOV_PART_RECORDS)
        cgov_record_flush(r);
}

#endif /* CGOV_RECORD_H */
