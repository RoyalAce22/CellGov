#!/bin/bash
# Build the ppu_issue_mix_switch probe: a timed loop in two halves beside
# a sibling thread that changes instruction class between them.
NAME=ppu_issue_mix_switch
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
