#!/bin/bash
# Build the ppu_lv2_call_paths probe: one timed loop per LV2 call on its
# error path, or untimed by ppu_lv2_call_cost, each timed with mftb.
NAME=ppu_lv2_call_paths
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
