/* Host frame-slot self-check of lv2_semaphore_refusals_wakes.
 *
 * It includes ppu/layout.h, the same header of slot offsets the PPU
 * program uses to place its results, expands SEMW_SLOT_TABLE, and
 * checks that
 *   - every slot lies inside the payload,
 *   - no two slots overlap,
 *   - every byte of the payload belongs to exactly one slot,
 *   - the payload size equals the size of the manifest's result region
 *     (read out of manifest.toml, not copied here).
 *
 * It is a host program: build and run it with the host's gcc, not in
 * the ps3dev image, from this test's directory:
 *
 *   cd tests/micro/lv2/lv2_semaphore_refusals_wakes
 *   gcc -O2 -Wall -Wextra -o host_check host_check.c && ./host_check
 *
 * It prints the slot map and exits 0 when every check passes. Run it
 * after every change to the layout.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ppu/layout.h"

#define SLOT_BYTES 4u

struct slot {
    const char *name;
    unsigned offset;
};

#define SLOT_ROW(name, index) { name, (unsigned)(index) * SLOT_BYTES },
static const struct slot slots[] = { SEMW_SLOT_TABLE(SLOT_ROW) };
#define NSLOTS ((unsigned)(sizeof slots / sizeof slots[0]))

/* The size of the "result" region of manifest.toml, or 0 when the file
 * or the region is not found. The region is written as
 *   { name = "result", addr = 0, size = 616 },
 */
static unsigned manifest_result_size(const char *path)
{
    char line[512];
    unsigned size = 0;
    FILE *f = fopen(path, "r");

    if (f == NULL)
        return 0;
    while (fgets(line, sizeof line, f) != NULL) {
        const char *name = strstr(line, "name = \"result\"");
        const char *at;
        if (name == NULL)
            continue;
        at = strstr(line, "size = ");
        if (at == NULL)
            continue;
        size = (unsigned)strtoul(at + 7, NULL, 0);
        break;
    }
    fclose(f);
    return size;
}

int main(void)
{
    unsigned char *owner_set;
    unsigned *owner;
    unsigned i, b, bad = 0;
    unsigned manifest_size;

    printf("payload: %u slots, %u bytes\n", NSLOTS, (unsigned)SEMW_RESULT_BYTES);

    owner_set = calloc(SEMW_RESULT_BYTES, 1);
    owner = malloc(SEMW_RESULT_BYTES * sizeof *owner);
    if (owner_set == NULL || owner == NULL) {
        fprintf(stderr, "host_check: out of memory\n");
        return 2;
    }

    for (i = 0; i < NSLOTS; i++) {
        printf("  +%4u %-24s\n", slots[i].offset, slots[i].name);

        /* inside the payload */
        if (slots[i].offset + SLOT_BYTES > SEMW_RESULT_BYTES) {
            fprintf(stderr, "host_check: slot %s at +%u runs past the %u-byte payload\n",
                    slots[i].name, slots[i].offset, (unsigned)SEMW_RESULT_BYTES);
            bad++;
            continue;
        }
        if (slots[i].offset % SLOT_BYTES != 0) {
            fprintf(stderr, "host_check: slot %s at +%u is not word aligned\n",
                    slots[i].name, slots[i].offset);
            bad++;
            continue;
        }
        /* no two slots overlap */
        for (b = slots[i].offset; b < slots[i].offset + SLOT_BYTES; b++) {
            if (owner_set[b]) {
                fprintf(stderr, "host_check: byte +%u belongs to both %s and %s\n",
                        b, slots[owner[b]].name, slots[i].name);
                bad++;
            } else {
                owner_set[b] = 1;
                owner[b] = i;
            }
        }
    }

    /* every byte of the payload belongs to exactly one slot */
    for (b = 0; b < SEMW_RESULT_BYTES; b++) {
        if (!owner_set[b]) {
            fprintf(stderr, "host_check: byte +%u belongs to no slot\n", b);
            bad++;
        }
    }

    /* the payload is the manifest's result region */
    manifest_size = manifest_result_size("manifest.toml");
    if (manifest_size == 0) {
        fprintf(stderr, "host_check: no result region in ./manifest.toml"
                        " (run this from the test directory)\n");
        bad++;
    } else if (manifest_size != SEMW_RESULT_BYTES) {
        fprintf(stderr, "host_check: manifest result region is %u bytes,"
                        " the payload is %u\n",
                manifest_size, (unsigned)SEMW_RESULT_BYTES);
        bad++;
    } else {
        printf("manifest result region: %u bytes\n", manifest_size);
    }

    free(owner_set);
    free(owner);

    if (bad != 0) {
        fprintf(stderr, "host_check: %u problem(s)\n", bad);
        return 1;
    }
    printf("host_check: %u slots tile %u bytes, no gap and no overlap\n",
           NSLOTS, (unsigned)SEMW_RESULT_BYTES);
    return 0;
}
