/* Host check of the record packing of spu_int_multiply_forms. It needs no
 * SPU and no console: it runs spu/cases.h, the case table the SPU
 * program runs, through cgov_record_case and cgov_record_flush, the
 * recorder the SPU program uses, into an array that stands in for the
 * PPU program's result buffer, and then checks that
 *
 *   - the buffer holds one record per case at CGOV_RECORD_BYTES stride,
 *     each holding the instruction word, the four input quadwords and
 *     the result quadword the recorder was handed, so no record was
 *     overwritten and the result of every case survived;
 *   - every part the recorder handed out was a legal MFC transfer
 *     [CBEA p:80] that landed inside the result buffer and nowhere near
 *     the payload header, and nothing was written past the part buffer,
 *     whose trailing guard quadwords keep their fill;
 *   - the case count, the payload size ppu/main.c allocates and the
 *     result region size in manifest.toml agree with the record size,
 *     and the frame stays inside the 300000-byte budget.
 *
 * A stride smaller than the record, which overwrites each result with
 * the next case's first quadword and writes one quadword past the part
 * buffer, fails the first and the second check.
 *
 * Build and run it with any host compiler, from the test directory:
 *
 *   cc -O2 -Wall -o record_check spu/record_check.c
 *   ./record_check manifest.toml
 *
 * build.sh runs it where the build environment has a host compiler; the
 * pinned ps3dev image carries cross compilers only.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "record.h"

#define CHK_GUARD_QUADS 8u
#define CHK_FILL        0xEEu     /* what ppu/main.c poisons the buffer with */
#define CHK_EA_BASE     0x20000000u

/* The part buffer the SPU program keeps in its local store, with guard
 * quadwords behind it. */
static struct {
    cgov_record part[CGOV_PART_RECORDS];
    cgq guard[CHK_GUARD_QUADS];
} chk_ls;

static cgov_recorder chk_rec;
static unsigned int chk_failures;
static unsigned int chk_parts;
static unsigned int chk_n;

static void chk_fail(const char *what, unsigned int where)
{
    if (chk_failures < 10u)
        printf("record_check: %s (at %u)\n", what, where);
    chk_failures++;
}

static void chk_require(int ok, const char *what, unsigned int where)
{
    if (!ok)
        chk_fail(what, where);
}

static void chk_case(unsigned int word, const cgq *ra, const cgq *rb,
                     const cgq *rc, const cgq *rt);

#define CASE(word, ra, rb, rc, rt) chk_case((word), (ra), (rb), (rc), (rt))

#include "cases.h"

/* The main storage the DMA parts land in: the PPU program's result
 * buffer, sized exactly as ppu/main.c sizes it. */
static unsigned char chk_store[CGOV_RESULT_BYTES(CGOV_CASES)];

/* What each case handed the recorder. */
static cgov_record chk_expect[CGOV_CASES];

/* Stands in for the SPU program's dma_out. */
static void chk_put(const void *ls, unsigned int ea, unsigned int bytes)
{
    const unsigned char *src = (const unsigned char *)ls;

    chk_require(bytes != 0u && bytes % 16u == 0u && bytes <= 16384u,
                "a part is not a legal MFC transfer size", chk_parts);
    chk_require(ea % 16u == 0u,
                "a part is not quadword aligned", chk_parts);
    chk_require(src == (const unsigned char *)chk_ls.part,
                "a part does not start at the record buffer", chk_parts);
    chk_require(bytes <= sizeof chk_ls.part,
                "a part reads past the record buffer", chk_parts);
    chk_require(ea >= CHK_EA_BASE + CGOV_HEADER_BYTES,
                "a part lands in the payload header", chk_parts);
    chk_require((unsigned long)ea + bytes
                <= (unsigned long)CHK_EA_BASE + sizeof chk_store,
                "a part lands past the result buffer", chk_parts);
    if (chk_failures == 0u)
        memcpy(chk_store + (ea - CHK_EA_BASE), src, bytes);
    chk_parts++;
}

static void chk_case(unsigned int word, const cgq *ra, const cgq *rb,
                     const cgq *rc, const cgq *rt)
{
    cgq in[4];
    cgq result;
    cgov_record *want;
    unsigned int i;

    if (chk_n >= (unsigned int)CGOV_CASES) {
        chk_fail("the case table ran more cases than CGOV_CASES", chk_n);
        return;
    }
    in[0] = *ra;
    in[1] = *rb;
    in[2] = *rc;
    in[3] = *rt;
    /* A result no input and no fill can be mistaken for: each word
     * names its own case and slot. */
    for (i = 0; i < 4u; i++)
        result.w[i] = 0xA5A50000u + (chk_n << 2) + i;

    want = &chk_expect[chk_n];
    want->word.w[0] = word;
    want->word.w[1] = 0u;
    want->word.w[2] = 0u;
    want->word.w[3] = 0u;
    want->ra = in[0];
    want->rb = in[1];
    want->rc = in[2];
    want->rt = in[3];
    want->result = result;
    chk_n++;

    cgov_record_case(&chk_rec, word, in, &result);
}

/* The result region size manifest.toml declares: the number after the
 * first "size = " in the file, which is the one in memory_regions. */
static unsigned long chk_manifest_size(const char *path)
{
    static char text[1u << 16];
    FILE *f = fopen(path, "rb");
    size_t n;
    const char *p;

    if (f == NULL) {
        chk_fail("manifest.toml did not open", 0u);
        return 0u;
    }
    n = fread(text, 1u, sizeof text - 1u, f);
    fclose(f);
    text[n] = '\0';
    p = strstr(text, "size = ");
    if (p == NULL) {
        chk_fail("manifest.toml has no result region size", 0u);
        return 0u;
    }
    return strtoul(p + 7, NULL, 10);
}

int main(int argc, char **argv)
{
    const unsigned char *guard = (const unsigned char *)chk_ls.guard;
    unsigned int i;

    memset(chk_store, CHK_FILL, sizeof chk_store);
    memset(&chk_ls, CHK_FILL, sizeof chk_ls);

    chk_rec.part = chk_ls.part;
    chk_rec.held = 0u;
    chk_rec.kept = 0u;
    chk_rec.capacity = (unsigned int)CGOV_CASES;
    chk_rec.ea_base = CHK_EA_BASE + CGOV_HEADER_BYTES;
    chk_rec.put = chk_put;

    cgov_cases();
    cgov_record_flush(&chk_rec);

    chk_require(chk_n == (unsigned int)CGOV_CASES,
                "the case table ran a different number of cases", chk_n);
    chk_require(chk_rec.kept == (unsigned int)CGOV_CASES,
                "a case reached no record", chk_rec.kept);
    chk_require(chk_rec.held == 0u,
                "the last part was never moved out", chk_rec.held);
    chk_require(CGOV_RECORD_BYTES == 96u,
                "a record is not six quadwords", CGOV_RECORD_BYTES);
    chk_require(CGOV_RESULT_BYTES(CGOV_CASES) + 8u <= 300000u,
                "the result frame passes 300000 bytes",
                CGOV_RESULT_BYTES(CGOV_CASES));

    /* No part reached the words the PPU program writes. */
    for (i = 0; i < CGOV_HEADER_BYTES; i++)
        chk_require(chk_store[i] == CHK_FILL,
                    "a part overwrote the payload header", i);

    /* Every record, the result quadword included. */
    for (i = 0; i < (unsigned int)CGOV_CASES; i++) {
        const unsigned char *at = chk_store + CGOV_HEADER_BYTES
                                  + (unsigned long)i * CGOV_RECORD_BYTES;
        const cgov_record *want = &chk_expect[i];

        if (memcmp(at + 5u * sizeof(cgq), &want->result, sizeof(cgq)) != 0)
            chk_fail("the stored result is not the result handed to the recorder", i);
        else if (memcmp(at, want, sizeof *want) != 0)
            chk_fail("a stored instruction word or input quadword differs", i);
    }

    /* Nothing was written past the part buffer. */
    for (i = 0; i < sizeof chk_ls.guard; i++)
        chk_require(guard[i] == CHK_FILL,
                    "a record was written past the record buffer", i);

    if (argc > 1)
        chk_require(chk_manifest_size(argv[1]) == CGOV_RESULT_BYTES(CGOV_CASES),
                    "manifest.toml's result region is not the payload size",
                    (unsigned int)chk_manifest_size(argv[1]));

    printf("record_check: %u cases x %u bytes + %u header = %u payload bytes"
           " in %u DMA parts\n",
           (unsigned int)CGOV_CASES, CGOV_RECORD_BYTES, CGOV_HEADER_BYTES,
           CGOV_RESULT_BYTES(CGOV_CASES), chk_parts);
    if (chk_failures != 0u) {
        printf("record_check: %u failure(s)\n", chk_failures);
        return 1;
    }
    printf("record_check: ok\n");
    return 0;
}
