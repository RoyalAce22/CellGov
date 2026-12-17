#!/bin/bash
# Build the ppu_issue_victim_choice probe: which line of an L1 set a
# touch reload from memory replaces when a load hits a line of the set
# before the reload returns, and what that hit waits, timed with mftb.
NAME=ppu_issue_victim_choice
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
