#!/bin/bash
# Build the ppu_lv2_call_woken_forms probe: timed loops of a handoff
# between two threads through a semaphore, an event flag, an event queue
# and a condition variable, each timed with mftb.
NAME=ppu_lv2_call_woken_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
