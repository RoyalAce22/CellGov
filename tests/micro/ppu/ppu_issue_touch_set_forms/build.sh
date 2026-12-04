#!/bin/bash
# Build the ppu_issue_touch_set_forms probe: whether a load miss, an
# ldarx and a load across a sector wait for or hold an L1 set that
# touch reloads hold, timed with mftb.
NAME=ppu_issue_touch_set_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
