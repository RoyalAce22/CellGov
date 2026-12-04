#!/bin/bash
# Build the ppu_issue_touch_set_holds probe: how long a load miss and an
# ldarx hold their L1 set, and how long a load that waits for a set that
# touch reloads hold holds the instructions after it, timed with mftb.
NAME=ppu_issue_touch_set_holds
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
