/* PPU helpers for the microtests.
 *
 *   timebase()           reads the time base with mftb
 *   self_tls()           reads r13, the thread's TLS pointer, as a u32
 *   CGOV_DEFINE_PUT(buf) defines put(slot, v) over the test's buffer
 *
 * Include it after the PSL1GHT headers that define u64.
 */

#ifndef CGOV_PPU_H
#define CGOV_PPU_H

static inline u64 timebase(void)
{
    u64 tb;
    __asm__ volatile ("mftb %0" : "=r"(tb));
    return tb;
}

static unsigned int __attribute__((unused)) self_tls(void)
{
    unsigned long r13;
    __asm__ volatile ("mr %0, 13" : "=r"(r13));
    return (unsigned int)r13;
}

/* Defines static void put(unsigned slot, u64 v). put stores v
 * big-endian into the 8 bytes at buf + 8 * slot. buf is the test's own
 * byte array, so the test invokes the macro once after it declares buf.
 * A macro keeps put's call sites and its code the same as a copy in the
 * test. */
#define CGOV_DEFINE_PUT(buf)                                        \
    static void put(unsigned slot, u64 v)                           \
    {                                                               \
        unsigned i;                                                 \
        for (i = 0; i < 8; i++)                                     \
            (buf)[slot * 8 + i] = (unsigned char)(v >> (56 - 8 * i)); \
    }

#endif /* CGOV_PPU_H */
