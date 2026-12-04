#!/bin/bash
# Build the ppu_lv2_call_wait_ends probe: waits that end by their timeout,
# an event queue receive that a forced destroy ends, and a user-mode loop
# beside a higher-priority waiter that a spinner wakes, each timed with
# mftb.
NAME=ppu_lv2_call_wait_ends
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
