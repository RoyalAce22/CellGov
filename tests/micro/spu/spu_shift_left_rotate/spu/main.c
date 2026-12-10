/* SPU program for spu_shift_left_rotate: what the SPU computes for the
 * left shift and rotate forms shlh, shl, roth, rot, their quadword forms
 * shlqbi, shlqby, shlqbybi, rotqbi, rotqby and rotqbybi, and their
 * immediate forms.
 *
 * Every case builds one instruction word with the pinned register
 * fields RA = $70, RB = $71, RC = $72, RT = $73 (spu/cases.h holds the
 * encodings), runs exactly that one instruction on chosen operand
 * quadwords through cgov_run (spu/runner.S), and records the word, all
 * four input quadwords and the whole 128-bit result. Nothing is
 * reduced: a replay rebuilds the instruction word from the record and
 * compares all four result words.
 *
 * Result frame payload, big-endian words, DMA'd to the EA in argp:
 *
 *   [0]      the first PPU step that failed, 0 if none  } written by
 *   [1]      that step's return code                    } the PPU
 *   [2]      the thread group's join cause              } program
 *   [3]      the thread group's join status             }
 *   [4..10]  the return code of PPU steps 1 to 7        }
 *   [11]     0
 *   [12]     the number of cases the SPU program ran  } written by
 *   [13]     the bytes per case record (96)           } this program
 *   [14..15] 0
 *   then one 96-byte record per case, in the order spu/cases.h runs
 *   them:
 *     [0]      the 32-bit instruction word that ran
 *     [1..3]   0
 *     [4..7]   RA, the first input quadword
 *     [8..11]  RB, the second input quadword (0 when the form has none)
 *     [12..15] RC, the third input quadword (0 when the form has none)
 *     [16..19] the RT input quadword (0 when the form does not read RT)
 *     [20..23] the result quadword, RT after the instruction
 *
 * spu/record.h holds that record and the recorder that fills it, so one
 * record size sets the stride here, each DMA part's size and its offset
 * in main storage, the PPU program's buffer and the manifest's result
 * region. The records leave the local store in 15360-byte parts, so the
 * whole result never has to fit in the 256 KB local store
 * [Gschwind2006 p:20].
 */

#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#include "record.h"

#define DMA_TAG 0

extern void cgov_run(const cgq *in, cgq *out, unsigned int word);

static cgq inputs[4];
static cgq result;
static cgov_record part[CGOV_PART_RECORDS] __attribute__((aligned(128)));
static cgov_recorder rec;
static unsigned int n_cases;       /* cases run */

static void emit(unsigned int word, const cgq *ra, const cgq *rb,
                 const cgq *rc, const cgq *rt);

#define CASE(word, ra, rb, rc, rt) emit((word), (ra), (rb), (rc), (rt))

#include "cases.h"

/* ppu/main.c sizes the result buffer from the same case count. */
_Static_assert(CGOV_CASES == 1752, "the case count must equal CASES in ppu/main.c");

static void dma_out(const void *ls, unsigned int ea, unsigned int bytes)
{
    mfc_put((volatile void *)ls, ea, bytes, DMA_TAG, 0, 0);
    mfc_write_tag_mask(1 << DMA_TAG);
    mfc_read_tag_status_all();
}

/* Run one case and append its record. */
static void __attribute__((noinline)) emit(unsigned int word, const cgq *ra,
                                           const cgq *rb, const cgq *rc,
                                           const cgq *rt)
{
    inputs[0] = *ra;
    inputs[1] = *rb;
    inputs[2] = *rc;
    inputs[3] = *rt;
    cgov_run(inputs, &result, word);
    n_cases++;
    cgov_record_case(&rec, word, inputs, &result);
}

int main(unsigned long long spe_id,
         unsigned long long argp,
         unsigned long long envp)
{
    cgq counts;

    (void)spe_id;
    (void)envp;

    rec.part = part;
    rec.capacity = CGOV_CASES;
    rec.ea_base = (unsigned int)argp + CGOV_HEADER_BYTES;
    rec.put = dma_out;

    cgov_cases();
    cgov_record_flush(&rec);

    counts.w[0] = n_cases;
    counts.w[1] = CGOV_RECORD_BYTES;
    counts.w[2] = 0;
    counts.w[3] = 0;
    dma_out(&counts, (unsigned int)argp + CGOV_COUNT_OFFSET, 16);

    spu_thread_exit(0);
    return 0;
}
