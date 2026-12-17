#!/bin/bash
# Build the ppu_issue_touch_page probe: whether what a touch of a memory
# line costs follows its L1 set or its page, and what a load of an L2
# line in a new page costs, timed with mftb.
NAME=ppu_issue_touch_page
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
