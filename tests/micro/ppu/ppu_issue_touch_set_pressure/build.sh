#!/bin/bash
# Build the ppu_issue_touch_set_pressure probe: what touches of other
# lines in a load's L1 set cost the load, and when an earlier touch of
# the load's own line stops helping it, timed with mftb.
NAME=ppu_issue_touch_set_pressure
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
