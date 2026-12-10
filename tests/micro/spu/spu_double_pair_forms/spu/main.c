/* SPU program for spu_double_pair_forms: what the SPU computes for the
 * double-precision pair forms dfa, dfs and dfm and for frds, the
 * rounding of a double to a single.
 *
 * The program sets the floating-point status first: fscrwr writes zero,
 * which leaves the rounding mode of both double-precision slices at
 * round to nearest even and clears the sticky flags [SPU-ISA p:200
 * s:9.3] [SPU-ISA p:235]. Then every case of spu/table.h loads its
 * operand quadwords, runs exactly one instruction under test through
 * the kernel of spu/ops.S, and packs the instruction word, the input
 * quadwords it read and the whole 128-bit result into one record.
 *
 * The records leave the local store in parts of CGF_RING_RECS records,
 * by DMA, into the buffer whose effective address the PPU program
 * passes in argp. The result buffer is
 *
 *   bytes 0..63      the PPU program's header (it writes them)
 *   bytes 64..127    this program's header: the record count, the
 *                    record size, then 1 when it ran the whole table
 *                    and 2 when the count came out wrong
 *   bytes 128..      the records, CGF_REC_BYTES each
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define DMA_TAG 0

/* The kernel table of spu/ops.S. Kernel k is the two words at
 * cgov_kernels + 2 * k; the first of them is the instruction that runs,
 * which is what the record carries. */
extern unsigned int cgov_kernels[];

typedef vec_uint4 (*cgf_kern_fn)(vec_uint4, vec_uint4, vec_uint4);

#include "pack.h"

static unsigned int cgf_out_ea;

static void cgf_ring_flush(unsigned int first, unsigned int nrec)
{
    mfc_put((void *)cgf_ring,
            cgf_out_ea + CGF_HEADER_BYTES + first * CGF_REC_BYTES,
            nrec * CGF_REC_BYTES, DMA_TAG, 0, 0);
    mfc_write_tag_mask(1u << DMA_TAG);
    mfc_read_tag_status_all();
}

typedef union { cgq q; vec_uint4 v; } cgf_conv;

static inline vec_uint4 cgf_v(cgq q)
{
    cgf_conv u;

    u.q = q;
    return u.v;
}

static inline cgq cgf_q(vec_uint4 v)
{
    cgf_conv u;

    u.v = v;
    return u.q;
}

static unsigned int cgf_instr(unsigned int kern)
{
    return cgov_kernels[kern * 2];
}

/* Run one kernel on ($3, $4, $5) and take its result from $3. */
static cgq cgf_run(unsigned int kern, cgq x, cgq y, cgq z)
{
    cgf_kern_fn f = (cgf_kern_fn)(void *)(cgov_kernels + kern * 2);

    return cgf_q(f(cgf_v(x), cgf_v(y), cgf_v(z)));
}

/* A helper instruction that a case runs before the instruction under
 * test -- the product a fused form's addend classes are built from, or
 * the estimate a case of fi reads in RB. It gets no record of its own;
 * the case records its result as an input of the instruction under
 * test. */
static cgq __attribute__((unused)) cgf_helper(unsigned int kern, cgq x, cgq y, cgq z)
{
    return cgf_run(kern, x, y, z);
}

#include "table.h"

static unsigned int cgf_hdr[16] __attribute__((aligned(16)));

int main(unsigned long long spe_id,
         unsigned long long argp,
         unsigned long long envp)
{
    vec_uint4 zero = spu_splats(0u);
    unsigned int i;

    (void)spe_id;
    (void)envp;
    cgf_out_ea = (unsigned int)argp;

    /* Round to nearest even in both slices, sticky flags clear. */
    __asm__ volatile ("fscrwr %0" : : "r"(zero) : "memory");

    cgf_run_cases();
    cgf_pack_end();

    for (i = 0; i < 16; i++)
        cgf_hdr[i] = 0;
    cgf_hdr[0] = cgf_n;
    cgf_hdr[1] = CGF_REC_BYTES;
    cgf_hdr[2] = cgf_n == CGF_CASES ? 1u : 2u;
    mfc_put(cgf_hdr, cgf_out_ea + 64, 64, DMA_TAG, 0, 0);
    mfc_write_tag_mask(1u << DMA_TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(0);
    return 0;
}
