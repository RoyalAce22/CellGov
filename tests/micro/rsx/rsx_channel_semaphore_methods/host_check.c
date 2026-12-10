/* Host self-check of the result frame's slot layout.
 *
 * It includes ppu/slots.h, the same header ppu/main.c records through,
 * reads manifest.toml from the test directory, and checks that
 *
 *   1. every slot index is distinct, so no record overwrites another;
 *   2. every slot index lies inside the frame (0 <= slot < CGOV_WORDS);
 *   3. every word of the frame is a slot, so the frame holds no word
 *      the program never writes;
 *   4. CGOV_WORDS * 4 equals the size of the "result" region in
 *      [observe] memory_regions;
 *   5. the poll-count slots are exactly the [ps3] volatile list (the
 *      test reads no time base, so it has no time-base slots).
 *
 * Run it from the test directory:
 *
 *   gcc -std=c99 -Wall -Wextra -O2 -o host_check host_check.c && ./host_check
 *
 * It prints one line a check and exits 0 when every check passed. The
 * built binary is not committed; delete it after the run.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ppu/slots.h"

#define MANIFEST "manifest.toml"
#define MAX_VOLATILE 256

static int failures;

static void check(int ok, const char *what)
{
    printf("%-58s %s\n", what, ok ? "ok" : "FAILED");
    if (!ok)
        failures++;
}

/* Every slot index the program records into, in one array. */
static int slots[CGOV_WORDS * 2];
static int nslots;

static void add_slot(int slot)
{
    if (nslots >= (int)(sizeof slots / sizeof slots[0])) {
        printf("more slots than the frame can hold\n");
        exit(1);
    }
    slots[nslots++] = slot;
}

static void collect_slots(void)
{
    int i, k, s;

#define X(name) add_slot(name);
    CGOV_FIXED_SLOTS(X)
#undef X
    for (i = 0; i < CGOV_LABELS; i++)
        add_slot(W_LABEL_DIST(i));
    for (k = 0; k < CGOV_STEPS; k++) {
        add_slot(W_STEP_SEEN(k));
        add_slot(W_STEP_WORD(k));
        add_slot(W_STEP_POLLS(k));
    }
    for (s = 0; s < CGOV_SNAPS; s++)
        for (i = 0; i < CGOV_LABELS; i++)
            add_slot(W_SNAP(s, i));
}

static int poll_slots[MAX_VOLATILE];
static int npoll_slots;

static void collect_poll_slots(void)
{
    int k;

#define X(name) poll_slots[npoll_slots++] = name;
    CGOV_FIXED_POLL_SLOTS(X)
#undef X
    for (k = 0; k < CGOV_STEPS; k++)
        poll_slots[npoll_slots++] = W_STEP_POLLS(k);
}

/* Reads the whole manifest; exits when it cannot. */
static char *read_manifest(void)
{
    long len;
    char *text;
    FILE *f = fopen(MANIFEST, "rb");

    if (f == NULL) {
        printf("cannot open %s: run host_check from the test directory\n", MANIFEST);
        exit(1);
    }
    fseek(f, 0, SEEK_END);
    len = ftell(f);
    fseek(f, 0, SEEK_SET);
    text = malloc((size_t)len + 1);
    if (text == NULL || fread(text, 1, (size_t)len, f) != (size_t)len) {
        printf("cannot read %s\n", MANIFEST);
        exit(1);
    }
    text[len] = '\0';
    fclose(f);
    return text;
}

/* The value of "<key> = <number>" in one line, or -1. */
static long field(const char *line, const char *key)
{
    const char *at = strstr(line, key);

    if (at == NULL)
        return -1;
    at += strlen(key);
    while (*at == ' ' || *at == '=')
        at++;
    if (*at < '0' || *at > '9')
        return -1;
    return strtol(at, NULL, 10);
}

static int cmp_int(const void *a, const void *b)
{
    int x = *(const int *)a, y = *(const int *)b;
    return (x > y) - (x < y);
}

int main(void)
{
    static int seen[CGOV_WORDS];
    char *text = read_manifest();
    char *line, *next;
    long region_size = -1;
    int volatile_off[MAX_VOLATILE];
    int nvolatile = 0;
    int distinct = 1, inside = 1, gapless = 1, volatile_match = 1;
    int i;

    collect_slots();
    collect_poll_slots();

    for (i = 0; i < nslots; i++) {
        int slot = slots[i];

        if (slot < 0 || slot >= CGOV_WORDS) {
            inside = 0;
            continue;
        }
        if (seen[slot])
            distinct = 0;
        seen[slot] = 1;
    }
    for (i = 0; i < CGOV_WORDS; i++)
        if (!seen[i])
            gapless = 0;

    for (line = text; line != NULL; line = next) {
        next = strchr(line, '\n');
        if (next != NULL)
            *next++ = '\0';
        if (strstr(line, "name = \"result\"") != NULL)
            region_size = field(line, "size");
        else if (strstr(line, "region = \"result\"") != NULL) {
            long off = field(line, "offset");

            if (off < 0 || nvolatile >= MAX_VOLATILE) {
                printf("cannot read the volatile list of %s\n", MANIFEST);
                return 1;
            }
            volatile_off[nvolatile++] = (int)off;
        }
    }

    check(inside, "every slot index lies inside the frame");
    check(distinct, "every slot index is distinct");
    check(gapless, "every word of the frame is a slot");
    check(region_size == (long)CGOV_WORDS * 4,
          "CGOV_WORDS * 4 equals the result region size");
    if (region_size != (long)CGOV_WORDS * 4)
        printf("  CGOV_WORDS * 4 = %d, manifest size = %ld\n",
               CGOV_WORDS * 4, region_size);

    qsort(poll_slots, (size_t)npoll_slots, sizeof poll_slots[0], cmp_int);
    qsort(volatile_off, (size_t)nvolatile, sizeof volatile_off[0], cmp_int);
    if (nvolatile != npoll_slots)
        volatile_match = 0;
    else
        for (i = 0; i < npoll_slots; i++)
            if (volatile_off[i] != poll_slots[i] * 4)
                volatile_match = 0;
    check(volatile_match, "the poll-count slots are the volatile list");
    if (!volatile_match) {
        printf("  poll-count slots (%d):", npoll_slots);
        for (i = 0; i < npoll_slots; i++)
            printf(" w%d", poll_slots[i]);
        printf("\n  volatile offsets (%d):", nvolatile);
        for (i = 0; i < nvolatile; i++)
            printf(" %d", volatile_off[i]);
        printf("\n");
    }

    free(text);
    printf("%s: %d slots in %d words, %d volatile\n",
           failures ? "FAILED" : "passed", nslots, CGOV_WORDS, npoll_slots);
    return failures ? 1 : 0;
}
