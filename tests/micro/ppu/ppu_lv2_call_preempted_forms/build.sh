#!/bin/bash
# Build the ppu_lv2_call_preempted_forms probe: an LV2 call loop beside a
# higher-priority waiter that a spinner wakes, and an event flag handoff
# answered by a set or by a cancel, each timed with mftb.
NAME=ppu_lv2_call_preempted_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
