#!/bin/bash
# Build the ppu_lv2_call_live_errors probe: one timed loop per LV2 call
# that finds its object and then refuses, each timed with mftb.
NAME=ppu_lv2_call_live_errors
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
