#!/bin/bash
# Build the ppu_lv2_call_contended probe: timed loops of a yield with
# other threads runnable and of a semaphore handoff between two threads,
# each timed with mftb.
NAME=ppu_lv2_call_contended
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
