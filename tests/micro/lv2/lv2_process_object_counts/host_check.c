/* Frame-slot self-check for lv2_process_object_counts.
 *
 * It includes ppu/layout.h, the same header of slot offsets ppu/main.c
 * uses to place its results, and proves that
 *   - every slot lies inside the payload,
 *   - no two slots overlap,
 *   - every byte of the payload belongs to exactly one slot,
 *   - the payload size equals the size of the manifest's result region.
 * Run it after every change to the layout; it must pass.
 *
 * Build and run it with the host's gcc, from this directory:
 *
 *   gcc -std=c99 -Wall -Wextra -o host_check host_check.c && ./host_check
 *
 * It reads manifest.toml from the current directory, or from the path
 * given as its first argument.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ppu/layout.h"

#define MAX_SLOTS 4096

struct slot {
    const char *name;
    unsigned int index;
    unsigned int off;
    unsigned int size;
};

static struct slot slots[MAX_SLOTS];
static unsigned int nslots;
static unsigned char owner_set[LPO_RESULT_BYTES];
static unsigned int owner[LPO_RESULT_BYTES];

static int failures;

static void add(const char *name, unsigned int index, unsigned int off,
                unsigned int size)
{
    if (nslots >= MAX_SLOTS) {
        printf("FAIL: more than %d slots\n", MAX_SLOTS);
        exit(1);
    }
    slots[nslots].name = name;
    slots[nslots].index = index;
    slots[nslots].off = off;
    slots[nslots].size = size;
    nslots++;
}

static void build_slots(void)
{
    unsigned int k, s, c;

    add("fail_step", 0, LPO_OFF_FAIL_STEP, 8);
    add("fail_rc", 0, LPO_OFF_FAIL_RC, 8);
    add("sentinel_left", 0, LPO_OFF_SENTINEL_LEFT, 8);
    add("n_snapshots", 0, LPO_OFF_NSNAP, 8);
    add("n_classes", 0, LPO_OFF_NCLASS, 8);
    add("n_rc", 0, LPO_OFF_NRC, 8);
    add("n_id", 0, LPO_OFF_NID, 8);
    add("psfo_len", 0, LPO_OFF_PSFO_LEN, 8);

    for (k = 0; k < LPO_RCS; k++)
        add("rc", k, LPO_OFF_RC + 8u * k, 8);
    for (k = 0; k < LPO_IDS; k++)
        add("id", k, LPO_OFF_ID + 8u * k, 8);

    add("psfo_rc_valid", 0, LPO_OFF_PSFO_RC, 8);
    add("psfo_rc_null", 0, LPO_OFF_PSFO_RC + 8u, 8);

    /* The PARAM.SFO buffer is recorded byte for byte; it tiles the
     * payload in 8-byte slots like every other result. */
    for (k = 0; k < LPO_PSFO_BYTES / 8u; k++)
        add("psfo_buf", k, LPO_OFF_PSFO_BUF + 8u * k, 8);

    for (s = 0; s < LPO_SNAPS; s++) {
        for (c = 0; c < LPO_CLASSES; c++) {
            add("snap_rc", s * LPO_CLASSES + c, LPO_SNAP_RC(s, c), 8);
            add("snap_count", s * LPO_CLASSES + c, LPO_SNAP_COUNT(s, c), 8);
        }
    }
}

/* The size of the region named "result" in [observe] memory_regions. */
static long manifest_result_size(const char *path)
{
    FILE *f = fopen(path, "rb");
    char line[512];
    long size = -1;

    if (f == NULL) {
        printf("FAIL: cannot open %s\n", path);
        failures++;
        return -1;
    }
    while (fgets(line, sizeof(line), f) != NULL) {
        char *name = strstr(line, "name = \"result\"");
        char *sz;

        if (name == NULL)
            continue;
        sz = strstr(line, "size = ");
        if (sz == NULL)
            continue;
        size = strtol(sz + 7, NULL, 0);
        break;
    }
    fclose(f);
    if (size < 0) {
        printf("FAIL: no result region with a size in %s\n", path);
        failures++;
    }
    return size;
}

int main(int argc, char **argv)
{
    const char *manifest = argc > 1 ? argv[1] : "manifest.toml";
    unsigned int i, b;
    long region;

    build_slots();

    for (i = 0; i < nslots; i++) {
        struct slot *sl = &slots[i];

        if (sl->size == 0 || sl->off > LPO_RESULT_BYTES ||
            sl->size > LPO_RESULT_BYTES - sl->off) {
            printf("FAIL: slot %s[%u] at %u size %u is outside the %u-byte "
                   "payload\n", sl->name, sl->index, sl->off, sl->size,
                   (unsigned int)LPO_RESULT_BYTES);
            failures++;
            continue;
        }
        for (b = sl->off; b < sl->off + sl->size; b++) {
            if (owner_set[b]) {
                struct slot *other = &slots[owner[b]];

                printf("FAIL: slot %s[%u] at %u overlaps %s[%u] at %u "
                       "(byte %u)\n", sl->name, sl->index, sl->off,
                       other->name, other->index, other->off, b);
                failures++;
                break;
            }
            owner_set[b] = 1;
            owner[b] = i;
        }
    }

    for (b = 0; b < LPO_RESULT_BYTES; b++) {
        if (!owner_set[b]) {
            printf("FAIL: payload byte %u belongs to no slot\n", b);
            failures++;
            break;
        }
    }

    region = manifest_result_size(manifest);
    if (region >= 0 && region != (long)LPO_RESULT_BYTES) {
        printf("FAIL: the manifest's result region is %ld bytes, the payload "
               "is %u\n", region, (unsigned int)LPO_RESULT_BYTES);
        failures++;
    }

    if (failures != 0) {
        printf("%d failure(s)\n", failures);
        return 1;
    }
    printf("ok: %u slots tile the %u-byte payload, and the manifest's result "
           "region is %ld bytes\n", nslots, (unsigned int)LPO_RESULT_BYTES,
           region);
    return 0;
}
