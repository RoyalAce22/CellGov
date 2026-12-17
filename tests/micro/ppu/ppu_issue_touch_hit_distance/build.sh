#!/bin/bash
# Build the ppu_issue_touch_hit_distance probe: whether an L1 hit right
# after a touch of a memory line in its set waits longer than one a few
# instructions later, in two rounds, timed with mftb.
NAME=ppu_issue_touch_hit_distance
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
