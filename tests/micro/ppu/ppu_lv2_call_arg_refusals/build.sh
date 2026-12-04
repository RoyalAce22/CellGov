#!/bin/bash
# Build the ppu_lv2_call_arg_refusals probe: one timed loop per LV2 call
# refused for a null result pointer or a mutex another thread holds, each
# timed with mftb.
NAME=ppu_lv2_call_arg_refusals
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
