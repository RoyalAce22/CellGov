/* PPU probe: stores through two mappings of one shared-memory segment.
 *
 * The probe allocates one 256 MiB address area A (330) and one 1 MiB
 * segment M (332), and maps M twice with search-and-map (337): at X and
 * then at Y. Every byte of M is then at two effective addresses. At the
 * end it unmaps Y and X (335) and frees M (329) and A (331).
 *
 * Case c works on the word at offset LINE(c) of M, a line no other case
 * touches. Every trial first writes SENT there through X with an ordinary
 * store and a sync, then stores in program order through the mappings,
 * and then reads the word through X and through Y. TRIALS trials per
 * case, each with its own stored values.
 *   0  stw a X; stw b Y            the word holds b
 *   1  stw a Y; stw b X            the word holds b
 *   2  stw a X; stw b Y; stw c X   the word holds c
 *   3  stw a X; sth b Y at +2      the word holds a's high half and b
 *        first count: the load through X read the word that the stores
 *        leave
 *        second count: the load through Y read it
 *
 * Payload (big-endian u32 words):
 *   0  failed step (0 = none)   1  its return code   2  TRIALS
 *   3  A                        4  X                 5  Y
 *   6 + 2c, 7 + 2c  case c's two counts
 *  14  unmap X rc  15  unmap Y rc  16  free M rc  17  free A rc
 * Steps: 1 the area, 2 the segment, 3 the map at X, 4 the map at Y,
 * 5 Y equal to X (its code is 0). A failed step leaves every count 0.
 * A teardown word holds SKIP when its object was never made.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define KEYLESS   0xFFFF000000000000ULL
#define FLAG_1M   0x400
#define PROT_RW   0x40000
#define AREA      0x10000000ULL
#define MIB       0x100000ULL
#define SKIP      0xDEADD00Du

#define CASES  4
#define WORDS  18
#define TRIALS 32
#define SENT   0xA5A5A5A5u
#define LINE(c) (0x1000ul + 0x100ul * (unsigned long)(c))

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned int w32 __attribute__((aligned(8)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

static unsigned int unmap(u64 addr)
{
    w32 = 0xFFFFFFFFu;
    return (unsigned int)sc(SYS_MMAPPER_UNMAP_SHM, addr, EA(&w32), 0, 0);
}

static void put32(unsigned long p, unsigned int v)
{
    *(volatile unsigned int *)p = v;
}

static unsigned int get32(unsigned long p)
{
    return *(volatile unsigned int *)p;
}

/* One trial of case `c` with the values a, b, c3; adds its two counts. */
static void trial(unsigned int c, unsigned long x, unsigned long y,
                  unsigned int a, unsigned int b, unsigned int c3)
{
    unsigned long px = x + LINE(c), py = y + LINE(c);
    unsigned int want;

    put32(px, SENT);
    __sync_synchronize();
    switch (c) {
    case 0:
        put32(px, a);
        put32(py, b);
        want = b;
        break;
    case 1:
        put32(py, a);
        put32(px, b);
        want = b;
        break;
    case 2:
        put32(px, a);
        put32(py, b);
        put32(px, c3);
        want = c3;
        break;
    default:
        put32(px, a);
        *(volatile unsigned short *)(py + 2) = (unsigned short)b;
        want = (a & 0xFFFF0000u) | (b & 0xFFFFu);
        break;
    }
    result[6 + 2 * c] += get32(px) == want;
    result[7 + 2 * c] += get32(py) == want;
}

int main(void)
{
    unsigned int c, i;
    u64 rc, a = 0, m = 0, x = 0, y = 0;
    int have_a = 0, have_m = 0, have_x = 0, have_y = 0;

    memset((void *)result, 0, sizeof(result));
    result[2] = TRIALS;

    w32 = 0xFFFFFFFFu;
    rc = sc(SYS_MMAPPER_ALLOCATE_ADDRESS, AREA, FLAG_1M, AREA, EA(&w32));
    if (rc != 0) {
        result[0] = 1;
        result[1] = (unsigned int)rc;
        goto teardown;
    }
    a = w32;
    have_a = 1;
    result[3] = (unsigned int)a;

    w32 = 0xFFFFFFFFu;
    rc = sc(SYS_MMAPPER_ALLOCATE_SHM, KEYLESS, MIB, FLAG_1M, EA(&w32));
    if (rc != 0) {
        result[0] = 2;
        result[1] = (unsigned int)rc;
        goto teardown;
    }
    m = w32;
    have_m = 1;

    w32 = 0xFFFFFFFFu;
    rc = sc(SYS_MMAPPER_SEARCH_AND_MAP, a, m, PROT_RW, EA(&w32));
    if (rc != 0) {
        result[0] = 3;
        result[1] = (unsigned int)rc;
        goto teardown;
    }
    x = w32;
    have_x = 1;
    result[4] = (unsigned int)x;

    w32 = 0xFFFFFFFFu;
    rc = sc(SYS_MMAPPER_SEARCH_AND_MAP, a, m, PROT_RW, EA(&w32));
    if (rc != 0) {
        result[0] = 4;
        result[1] = (unsigned int)rc;
        goto teardown;
    }
    y = w32;
    have_y = 1;
    result[5] = (unsigned int)y;
    if (y == x) {
        result[0] = 5;
        result[1] = 0;
        goto teardown;
    }

    for (c = 0; c < CASES; c++) {
        for (i = 0; i < TRIALS; i++) {
            unsigned int base = 0x11223300u + (c << 4);
            trial(c, (unsigned long)x, (unsigned long)y,
                  base * 0x01010101u + i, 0x80000000u + (c << 8) + i,
                  0x40000000u + (c << 8) + i);
        }
    }

teardown:
    result[14] = have_x ? unmap(x) : SKIP;
    result[15] = have_y ? unmap(y) : SKIP;
    result[16] = have_m ? (unsigned int)sc(SYS_MMAPPER_FREE_SHM, m, 0, 0, 0) : SKIP;
    result[17] = have_a ? (unsigned int)sc(SYS_MMAPPER_FREE_ADDRESS, a, 0, 0, 0) : SKIP;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
