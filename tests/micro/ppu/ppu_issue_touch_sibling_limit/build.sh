#!/bin/bash
# Build the ppu_issue_touch_sibling_limit probe: timed touch and load
# runs to memory lines beside a sibling thread that touches memory
# lines in the same or in other L2 congruence classes.
NAME=ppu_issue_touch_sibling_limit
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
