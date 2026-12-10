/* Frame-slot self-check of lv2_event_flag_wake_order, for the host.
 *
 * It includes ppu/slots.h, the same header of slot offsets ppu/main.c
 * uses to place its results, and checks that
 *   - every slot lies wholly inside the payload,
 *   - no two slots overlap,
 *   - every byte of the payload belongs to exactly one slot,
 *   - the payload size equals the size of the manifest's result region
 *     (CGEF_RESULT_REGION_BYTES, kept beside the layout in slots.h).
 *
 * Build and run it with the host's gcc, from this directory -- not in
 * the ps3dev image:
 *
 *   gcc -O2 -Wall -Wextra -o host_check host_check.c && ./host_check
 *
 * It prints one line per check and exits non-zero on the first
 * failure. Run it after every change to the layout.
 */

#include <stdio.h>
#include <string.h>

#include "ppu/slots.h"

struct slot {
    const char *name;
    unsigned index;
};

static const struct slot slots[] = {
#define CGEF_SLOT_ROW(name, index) { #name, (index) },
    CGEF_SLOT_LIST(CGEF_SLOT_ROW)
#undef CGEF_SLOT_ROW
};

#define NSLOTS ((unsigned)(sizeof(slots) / sizeof(slots[0])))

static int failures;

static void fail(const char *what)
{
    printf("FAIL %s\n", what);
    failures++;
}

int main(void)
{
    static unsigned char owner_set[CGEF_RESULT_BYTES];
    static unsigned owner[CGEF_RESULT_BYTES];
    unsigned i, b, n;

    printf("slots: %u named, CGEF_SLOT_COUNT %u, payload %u bytes\n",
           NSLOTS, (unsigned)CGEF_SLOT_COUNT, (unsigned)CGEF_RESULT_BYTES);

    if (NSLOTS != (unsigned)CGEF_SLOT_COUNT)
        fail("the number of named slots is not CGEF_SLOT_COUNT");
    else
        printf("ok   every slot of the payload is named\n");

    if ((unsigned)CGEF_RESULT_BYTES != (unsigned)CGEF_RESULT_REGION_BYTES)
        fail("the payload size is not the manifest's result region size");
    else
        printf("ok   payload size == manifest result region (%u bytes)\n",
               (unsigned)CGEF_RESULT_REGION_BYTES);

    /* Every slot inside the payload, and no two slots overlapping: walk
     * the bytes each slot covers and claim them. */
    memset(owner_set, 0, sizeof(owner_set));
    for (i = 0; i < NSLOTS; i++) {
        unsigned long start = (unsigned long)slots[i].index * CGEF_SLOT_BYTES;
        unsigned long end = start + CGEF_SLOT_BYTES;

        if (end > (unsigned long)CGEF_RESULT_BYTES) {
            printf("FAIL slot %s (%u) runs past the payload: bytes %lu..%lu\n",
                   slots[i].name, slots[i].index, start, end - 1);
            failures++;
            continue;
        }
        for (b = (unsigned)start; b < (unsigned)end; b++) {
            if (owner_set[b]) {
                printf("FAIL slot %s (%u) overlaps slot %s (%u) at byte %u\n",
                       slots[i].name, slots[i].index,
                       slots[owner[b]].name, slots[owner[b]].index, b);
                failures++;
            } else {
                owner_set[b] = 1;
                owner[b] = i;
            }
        }
    }
    if (failures == 0)
        printf("ok   every slot is inside the payload and no two overlap\n");

    n = 0;
    for (b = 0; b < (unsigned)CGEF_RESULT_BYTES; b++) {
        if (!owner_set[b]) {
            if (n < 8)
                printf("FAIL payload byte %u belongs to no slot\n", b);
            n++;
        }
    }
    if (n != 0) {
        printf("FAIL %u payload bytes belong to no slot\n", n);
        failures++;
    } else {
        printf("ok   every payload byte belongs to exactly one slot\n");
    }

    if (failures != 0) {
        printf("%d check(s) failed\n", failures);
        return 1;
    }
    printf("all checks passed\n");
    return 0;
}
