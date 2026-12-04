#!/bin/bash
# Build the ppu_issue_units probe: timed FXU, FP and load
# chains beside a sibling thread that stalls the FXU or the VSU.
NAME=ppu_issue_units
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
