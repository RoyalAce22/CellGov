#!/bin/bash
# Build the ppu_issue_touch_block_load probe: what a load from memory
# costs after a touch or a dcbz of another line of its 4 KB block, and
# what one touch adds to a pass, timed with mftb.
NAME=ppu_issue_touch_block_load
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
