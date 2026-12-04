#!/bin/bash
# Build the ppu_issue_touch_flush probe: what dcbt, dcbtst and dcbf do
# to a later load, timed with mftb.
NAME=ppu_issue_touch_flush
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
