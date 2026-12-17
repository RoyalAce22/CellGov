#!/bin/bash
# Build the ppu_issue_shared_machines probe: timed store-miss runs beside
# a sibling thread whose own store misses hold the L2's machines.
NAME=ppu_issue_shared_machines
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
