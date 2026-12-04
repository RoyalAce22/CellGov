#!/bin/bash
# Build the ppu_issue_touch_set_split probe: whether a load across a
# sector that waits for an L1 set that touch reloads hold holds the
# instructions after it for that wait, timed with mftb.
NAME=ppu_issue_touch_set_split
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
