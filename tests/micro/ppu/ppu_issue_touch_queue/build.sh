#!/bin/bash
# Build the ppu_issue_touch_queue probe: how many later touches in a
# load's L1 set the load waits behind after a touch of its own line, as
# the count, a second touch, a wait and the spacing change, timed with
# mftb.
NAME=ppu_issue_touch_queue
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
