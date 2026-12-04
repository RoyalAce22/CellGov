#!/bin/bash
# Build the ppu_lv2_call_sibling probe: timed loops of a cheap LV2 call
# and of a yield beside a sibling thread that runs user-mode work or LV2
# calls, each timed with mftb.
NAME=ppu_lv2_call_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
