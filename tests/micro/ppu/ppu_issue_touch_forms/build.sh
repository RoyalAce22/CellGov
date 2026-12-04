#!/bin/bash
# Build the ppu_issue_touch_forms probe: what the other dcbt and dcbtst
# forms, a touch of an L2 line and dcbst or dcbf of a modified line do to
# a later load, timed with mftb.
NAME=ppu_issue_touch_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
