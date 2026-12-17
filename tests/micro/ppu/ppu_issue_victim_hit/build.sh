#!/bin/bash
# Build the ppu_issue_victim_hit probe: what a hit on a touch reload's
# victim line costs before the reload returns, what nops before a
# dependent multiply chain cost, and where the cycles of a load-and-add
# link go, timed with mftb.
NAME=ppu_issue_victim_hit
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
