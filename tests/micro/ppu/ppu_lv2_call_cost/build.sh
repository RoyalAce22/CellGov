#!/bin/bash
# Build the ppu_lv2_call_cost probe: one timed loop per LV2 call class,
# each timed with mftb.
NAME=ppu_lv2_call_cost
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
