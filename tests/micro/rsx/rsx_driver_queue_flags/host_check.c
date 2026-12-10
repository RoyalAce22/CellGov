/* Host self-check of the rsx_driver_queue_flags result frame.
 *
 * It includes ppu/frame_layout.h, the same header ppu/main.c stores
 * through, enumerates every slot the program records into, and checks:
 *   - every slot index is distinct, so no record overwrites another;
 *   - every slot lies inside the frame, and the slots cover it;
 *   - the frame size equals the result region's size in manifest.toml;
 *   - the set of poll-count slots equals the manifest's volatile list.
 *
 * Run it from this directory:
 *
 *   gcc -std=c99 -Wall -Wextra -O2 -o host_check host_check.c && ./host_check
 *
 * It reads manifest.toml from the working directory and prints "ok" with
 * the frame size when every check passes. Delete the built binary
 * afterwards; only the source is committed.
 */

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ppu/frame_layout.h"

#define MAX_SLOTS (DQ_FRAME_WORDS + 64)

static int slot[MAX_SLOTS];
static int slot_count;
static const char *slot_name[MAX_SLOTS];

static int failures;

static void fail(const char *fmt, ...)
    __attribute__((format(printf, 1, 2)));

static void fail(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    fputs("FAIL: ", stderr);
    vfprintf(stderr, fmt, ap);
    fputc('\n', stderr);
    va_end(ap);
    failures++;
}

static void add(int index, const char *name)
{
    if (slot_count >= MAX_SLOTS) {
        fail("more slots than MAX_SLOTS (%d)", MAX_SLOTS);
        exit(1);
    }
    slot_name[slot_count] = name;
    slot[slot_count++] = index;
}

/* Every slot ppu/main.c records into, in frame order. */
static void enumerate_slots(void)
{
    int h, m, i;

    add(W_ALLOC_RC, "alloc rc");
    add(W_RSXINIT_RC, "rsxInit rc");
    add(W_LABEL0_ADDR, "label 0 address");
    add(W_DRIVER_INFO, "driver-info address");
    add(W_DI_VERSION, "driver version");
    add(W_DI_CHANNEL, "hardware channel");
    add(W_SANITY_OK, "sanity ok");
    add(W_PAGE_ATTR_RC, "page attribute rc");
    add(W_PA_ATTR_HI, "attribute high");
    add(W_PA_ATTR_LO, "attribute low");
    add(W_PA_RIGHT_HI, "access right high");
    add(W_PA_RIGHT_LO, "access right low");
    add(W_PA_PAGE_SIZE, "page size");
    add(W_PA_PAD, "page attribute pad");
    add(W_WRITABLE, "writable");
    add(W_SKIPPED, "classes skipped");
    add(W_SKIP_REASON, "skip reason");
    add(W_FIRST_FAIL, "first failed step");
    add(W_TIMEOUT_STEP, "timeout step");
    add(W_TIMEOUT_HEAD, "timeout head");
    add(W_TIMEOUT_ARG, "timeout argument");
    add(W_TIMEOUT_METHOD, "timeout method");
    add(W_METHODS_SENT, "methods sent");
    add(W_HEADS_DONE, "heads done");
    add(W_RESTORED, "restored");
    add(W_DRAIN_OK, "drain ok");
    add(W_PA_ADDR, "page attribute address");
    add(W_REF_FIRST, "first reference value");

    for (h = 0; h < DQ_HEADS; h++) {
        add(W_SNAP_BELOW(W_START_SNAP, h), "start snapshot, below");
        add(W_SNAP_FLAG(W_START_SNAP, h), "start snapshot, flag");
        add(W_SNAP_ABOVE(W_START_SNAP, h), "start snapshot, above");
    }

    for (m = 0; m < DQ_METHODS; m++) {
        add(W_M_HEAD(m), "method head");
        add(W_M_ARG(m), "method argument");
        add(W_M_BEFORE(m), "flag word before");
        add(W_M_REF(m), "flag word at the reference");
        add(W_M_SLEEP(m), "flag word after the sleep");
    }

    for (h = 0; h < DQ_HEADS; h++) {
        for (i = 0; i < DQ_HEADS; i++) {
            add(W_SNAP_BELOW(W_CLASS5_SNAP(h), i), "class 5 snapshot, below");
            add(W_SNAP_FLAG(W_CLASS5_SNAP(h), i), "class 5 snapshot, flag");
            add(W_SNAP_ABOVE(W_CLASS5_SNAP(h), i), "class 5 snapshot, above");
        }
    }

    for (h = 0; h < DQ_HEADS; h++) {
        add(W_SNAP_BELOW(W_END_SNAP, h), "end snapshot, below");
        add(W_SNAP_FLAG(W_END_SNAP, h), "end snapshot, flag");
        add(W_SNAP_ABOVE(W_END_SNAP, h), "end snapshot, above");
    }

    for (m = 0; m < DQ_METHODS; m++)
        add(W_M_POLLS(m), "method poll count");
    add(W_DRAIN_POLLS, "drain poll count");
}

/* The poll-count slots, as a sorted list. */
static int poll_slot[DQ_POLL_SLOTS];

static void enumerate_poll_slots(void)
{
    int m;

    for (m = 0; m < DQ_METHODS; m++)
        poll_slot[m] = W_M_POLLS(m);
    poll_slot[DQ_METHODS] = W_DRAIN_POLLS;
}

/* manifest.toml, read as text: the result region's size, and the word
 * indices its volatile entries cover. */

static char *read_manifest(const char *path)
{
    FILE *f = fopen(path, "rb");
    long len;
    char *buf;

    if (f == NULL) {
        fail("cannot open %s", path);
        exit(1);
    }
    fseek(f, 0, SEEK_END);
    len = ftell(f);
    fseek(f, 0, SEEK_SET);
    buf = malloc((size_t)len + 1);
    if (buf == NULL || fread(buf, 1, (size_t)len, f) != (size_t)len) {
        fail("cannot read %s", path);
        exit(1);
    }
    buf[len] = '\0';
    fclose(f);
    return buf;
}

/* The decimal value of "<key> = <number>" inside one line, or -1. */
static long field(const char *line, const char *key)
{
    const char *p = strstr(line, key);

    if (p == NULL)
        return -1;
    p += strlen(key);
    while (*p == ' ' || *p == '\t')
        p++;
    if (*p != '=')
        return -1;
    p++;
    while (*p == ' ' || *p == '\t')
        p++;
    if (*p < '0' || *p > '9')
        return -1;
    return strtol(p, NULL, 10);
}

/* A comment line, which the layout comment uses for the same words. */
static int is_comment(const char *line)
{
    while (*line == ' ' || *line == '\t')
        line++;
    return *line == '#';
}

int main(void)
{
    char *text = read_manifest("manifest.toml");
    char *line, *next;
    long region_size = -1;
    int in_volatile = 0;
    static char covered[DQ_FRAME_WORDS];
    static char volatile_word[DQ_FRAME_WORDS];
    int i, volatile_words = 0;

    enumerate_slots();
    enumerate_poll_slots();

    /* Distinct, and inside the frame. */
    for (i = 0; i < slot_count; i++) {
        int s = slot[i];

        if (s < 0 || s >= DQ_FRAME_WORDS) {
            fail("slot %d (%s) is outside the frame of %d words",
                 s, slot_name[i], DQ_FRAME_WORDS);
            continue;
        }
        if (covered[s]) {
            fail("slot %d (%s) is already recorded into", s, slot_name[i]);
            continue;
        }
        covered[s] = 1;
    }
    for (i = 0; i < DQ_FRAME_WORDS; i++) {
        if (!covered[i])
            fail("frame word %d is in no record", i);
    }
    if (slot_count != DQ_FRAME_WORDS)
        fail("%d slots for a frame of %d words", slot_count, DQ_FRAME_WORDS);

    /* manifest.toml: the result region's size, and the volatile list. */
    for (line = text; line != NULL && *line != '\0'; line = next) {
        next = strchr(line, '\n');
        if (next != NULL)
            *next++ = '\0';
        if (is_comment(line))
            continue;
        if (strstr(line, "volatile") != NULL)
            in_volatile = 1;
        if (strstr(line, "memory_regions") != NULL)
            in_volatile = 0;
        if (strstr(line, "name = \"result\"") != NULL) {
            region_size = field(line, "size");
            continue;
        }
        if (in_volatile && strstr(line, "region = \"result\"") != NULL) {
            long off = field(line, "offset");
            long size = field(line, "size");
            long w;

            if (off < 0 || size < 0 || off % 4 != 0 || size % 4 != 0) {
                fail("volatile entry with no 4-byte aligned offset and size: %s",
                     line);
                continue;
            }
            for (w = off / 4; w < (off + size) / 4; w++) {
                if (w < 0 || w >= DQ_FRAME_WORDS) {
                    fail("volatile word %ld is outside the frame", w);
                    continue;
                }
                if (volatile_word[w])
                    fail("volatile word %ld listed twice", w);
                volatile_word[w] = 1;
                volatile_words++;
            }
        }
    }

    if (region_size < 0)
        fail("manifest.toml has no result region with a size");
    else if (region_size != DQ_FRAME_BYTES)
        fail("result region is %ld bytes, the frame is %d",
             region_size, DQ_FRAME_BYTES);

    /* The volatile list is exactly the poll-count slots. */
    for (i = 0; i < DQ_POLL_SLOTS; i++) {
        if (!volatile_word[poll_slot[i]])
            fail("poll-count word %d is not volatile in manifest.toml",
                 poll_slot[i]);
    }
    if (volatile_words != DQ_POLL_SLOTS)
        fail("manifest.toml marks %d words volatile, there are %d poll counts",
             volatile_words, DQ_POLL_SLOTS);
    for (i = 0; i < DQ_FRAME_WORDS; i++) {
        int is_poll = (i >= W_POLLS && i < W_POLLS + DQ_POLL_SLOTS);

        if (volatile_word[i] && !is_poll)
            fail("word %d is volatile in manifest.toml but is no poll count", i);
    }

    free(text);
    if (failures != 0) {
        fprintf(stderr, "%d failure(s)\n", failures);
        return 1;
    }
    printf("ok: %d words, %d bytes, %d methods, %d poll counts\n",
           DQ_FRAME_WORDS, DQ_FRAME_BYTES, DQ_METHODS, DQ_POLL_SLOTS);
    return 0;
}
