/* Host check of the record packing of spu_constant_forms.
 *
 * It is not an emulator and it runs no SPU instruction. It runs the
 * packing code the SPU program runs -- spu/pack.h, included here with
 * CGOV_PACK_IMPL exactly as spu/main.c includes it -- over the whole
 * case table of spu/cases.h, with a value in every field of every
 * record that no other case and no other field uses, and then checks
 * that the payload image holds every record at its own place and that
 * each stored word equals the word the packer was handed:
 *
 *   - record i lies at word CGOV_HEADER_WORDS + i * CGOV_REC_WORDS,
 *     computed flat, while the packer gets there through its part and
 *     in-part counters;
 *   - all CGOV_REC_WORDS words of every record are stored, so no record
 *     is cut short;
 *   - no record overwrites another: every word of the record area is
 *     written exactly once, and the fill the image starts with is gone;
 *   - nothing is written past the payload, which a guard area after it
 *     catches, nor into the header, which the PPU program owns;
 *   - the case count is CGOV_CASES and the ordinal of record i is i;
 *   - the payload is CGOV_PAYLOAD_BYTES bytes, the size the manifest's
 *     result region gives.
 *
 * The packer stores words, not bytes, so this check is independent of
 * the host's byte order: on the SPU a word store is already the
 * big-endian word the frame carries.
 *
 * It also checks the instruction word arithmetic the case table's
 * comments rest on: the immediate of each case, placed in the field at
 * CGOV_IMM_SHIFT, reads back out of the word unchanged.
 *
 * Build and run it on the host, from this directory:
 *
 *   gcc -std=c99 -Wall -Wextra -O2 -o host_check host_check.c && ./host_check
 *   ./host_check --list     the ordinal, name and word of every case
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "spu/cases.h"

/* The sizes first, so the image below can be declared; the packer
 * itself comes in further down, once its flush is in scope. */
#include "spu/pack.h"

/* The size the manifest's [observe] result region gives. */
#define MANIFEST_REGION_SIZE 13808

#define GUARD_WORDS 32

static unsigned int image[CGOV_PAYLOAD_BYTES / 4 + GUARD_WORDS];
static unsigned int written[CGOV_PAYLOAD_BYTES / 4 + GUARD_WORDS];

#define FILL 0xeeeeeeeeu

static int failures;

static void complain(const char *what, unsigned int where,
                     unsigned int want, unsigned int got)
{
    printf("FAIL %s at %u: want 0x%08x, got 0x%08x\n", what, where, want, got);
    failures++;
}

static void host_flush(const unsigned int *words, unsigned int part,
                       unsigned int nrec);

#define CGOV_PACK_FLUSH(words, part, nrec) host_flush((words), (part), (nrec))
#define CGOV_PACK_IMPL
#include "spu/pack.h"

static struct cgov_packer packer;

/* Every record handed to the packer, in order. */
static cgov_rec handed[CGOV_CASES];
static char names[CGOV_CASES][48];
static unsigned int handed_n;

/* The host stand-in for the SPU program's DMA part: it moves nrec
 * records from the packer's buffer into the payload image at the part's
 * offset, the same arithmetic the SPU program's mfc_put uses. */
static void host_flush(const unsigned int *words, unsigned int part,
                       unsigned int nrec)
{
    unsigned int base = CGOV_HEADER_WORDS + part * CGOV_PART_WORDS;
    unsigned int n = nrec * CGOV_REC_WORDS;
    unsigned int j;

    if (nrec == 0 || nrec > CGOV_PART_RECORDS) {
        printf("FAIL part %u moves %u records\n", part, nrec);
        failures++;
        return;
    }
    if (base + n > CGOV_PAYLOAD_BYTES / 4) {
        printf("FAIL part %u runs past the payload\n", part);
        failures++;
        return;
    }
    for (j = 0; j < n; j++) {
        image[base + j] = words[j];
        written[base + j]++;
    }
}

static void hand(const cgov_rec *r)
{
    if (handed_n >= CGOV_CASES) {
        printf("FAIL the case table holds more than CGOV_CASES cases\n");
        failures++;
        exit(1);
    }
    handed[handed_n++] = *r;
    cgov_pack(&packer, r);
}

/* One case: the instruction word the form and the immediate make, and a
 * value in every other field that is unique to this case. */
static void expect(const char *form, const char *name, unsigned int opcode,
                   long imm, unsigned int mask)
{
    unsigned int i = handed_n;
    unsigned int field = (unsigned int)imm & mask;
    cgov_rec r;
    unsigned int k;

    r.w[0] = opcode | (field << CGOV_IMM_SHIFT);
    r.w[1] = i;
    r.w[2] = 0;
    r.w[3] = 0;
    for (k = 0; k < 4; k++) {
        r.w[4 + k] = 0x50000000u + i * 16u + k;   /* the RT the form found */
        r.w[8 + k] = 0x90000000u + i * 16u + k;   /* the result */
    }

    /* The immediate must read back out of the word unchanged, and must
     * not have run into the opcode. */
    if (((r.w[0] >> CGOV_IMM_SHIFT) & mask) != field)
        complain("immediate field", i, field,
                 (r.w[0] >> CGOV_IMM_SHIFT) & mask);
    if ((r.w[0] & ~(mask << CGOV_IMM_SHIFT)) != opcode)
        complain("opcode", i, opcode, r.w[0] & ~(mask << CGOV_IMM_SHIFT));

    snprintf(names[i], sizeof(names[i]), "%s/%s", form, name);
    hand(&r);
}

static void expect_iohl(const char *name, long imm, const char *rt_name)
{
    unsigned int i = handed_n;

    expect("iohl", name, CGOV_OP_IOHL, imm, 0xffffu);
    snprintf(names[i], sizeof(names[i]), "iohl/%s/%s", name, rt_name);
}

#define RT_NAME(NAME, A, B, C, D) #NAME,
static const char *rt_names[CGOV_RT_COUNT] = { CGOV_RT_LIST(RT_NAME) };

#define H_ILH(NAME, IMM)   expect("ilh",   #NAME, CGOV_OP_ILH,   (IMM), 0xffffu);
#define H_ILHU(NAME, IMM)  expect("ilhu",  #NAME, CGOV_OP_ILHU,  (IMM), 0xffffu);
#define H_IL(NAME, IMM)    expect("il",    #NAME, CGOV_OP_IL,    (IMM), 0xffffu);
#define H_ILA(NAME, IMM)   expect("ila",   #NAME, CGOV_OP_ILA,   (IMM), 0x3ffffu);
#define H_FSMBI(NAME, IMM) expect("fsmbi", #NAME, CGOV_OP_FSMBI, (IMM), 0xffffu);

#define H_IOHL(NAME, IMM)                                                  \
    do {                                                                   \
        unsigned int k_;                                                   \
        for (k_ = 0; k_ < CGOV_RT_COUNT; k_++)                             \
            expect_iohl(#NAME, (IMM), rt_names[k_]);                       \
    } while (0);

#define H_IOHL_EXTRA(NAME, IMM) expect_iohl(#NAME, (IMM), "rt_hi_clear");

int main(int argc, char **argv)
{
    unsigned int i, j, k;

    if (CGOV_PAYLOAD_BYTES != MANIFEST_REGION_SIZE) {
        printf("FAIL payload %d bytes, manifest region %d bytes\n",
               CGOV_PAYLOAD_BYTES, MANIFEST_REGION_SIZE);
        failures++;
    }

    for (i = 0; i < sizeof(image) / sizeof(image[0]); i++)
        image[i] = FILL;

    CGOV_I16_LIST(H_ILH)
    CGOV_I16_LIST(H_ILHU)
    CGOV_I16_LIST(H_IL)
    CGOV_I18_LIST(H_ILA)
    CGOV_I16_LIST(H_IOHL)
    CGOV_IOHL_EXTRA_LIST(H_IOHL_EXTRA)
    CGOV_FSMBI_LIST(H_FSMBI)

    cgov_pack_end(&packer);

    if (handed_n != CGOV_CASES) {
        printf("FAIL the case table holds %u cases, CGOV_CASES is %d\n",
               handed_n, CGOV_CASES);
        failures++;
    }
    if (packer.total != handed_n) {
        printf("FAIL the packer took %u of %u records\n",
               packer.total, handed_n);
        failures++;
    }
    if (packer.in_part != 0) {
        printf("FAIL %u records were never flushed\n", packer.in_part);
        failures++;
    }

    /* Every record where a flat offset puts it, word for word. */
    for (i = 0; i < handed_n; i++) {
        unsigned int at = CGOV_HEADER_WORDS + i * CGOV_REC_WORDS;

        for (j = 0; j < CGOV_REC_WORDS; j++) {
            if (image[at + j] != handed[i].w[j])
                complain("record word", at + j, handed[i].w[j],
                         image[at + j]);
            if (written[at + j] != 1)
                complain("times written", at + j, 1, written[at + j]);
        }
        if (handed[i].w[1] != i)
            complain("ordinal", i, i, handed[i].w[1]);
    }

    /* The header belongs to the PPU program, and nothing lies past the
     * payload. */
    for (i = 0; i < CGOV_HEADER_WORDS; i++)
        if (image[i] != FILL || written[i] != 0)
            complain("header word touched", i, FILL, image[i]);
    for (i = 0; i < GUARD_WORDS; i++) {
        k = CGOV_PAYLOAD_BYTES / 4 + i;
        if (image[k] != FILL || written[k] != 0)
            complain("guard word touched", k, FILL, image[k]);
    }

    if (argc > 1 && strcmp(argv[1], "--list") == 0)
        for (i = 0; i < handed_n; i++)
            printf("%4u\t%-32s\t0x%08x\n", i, names[i], handed[i].w[0]);

    printf("%s: %d cases, record %d bytes, header %d bytes, payload %d bytes,"
           " %u DMA parts of up to %d bytes\n",
           failures == 0 ? "PASS" : "FAIL", CGOV_CASES, CGOV_REC_BYTES,
           CGOV_HEADER_BYTES, CGOV_PAYLOAD_BYTES, packer.part,
           CGOV_PART_BYTES);
    return failures == 0 ? 0 : 1;
}
