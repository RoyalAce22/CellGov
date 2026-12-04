#!/bin/bash
# Build the ppu_issue_viq_layout probe: a timed loop beside a sibling
# thread whose round starts with no op, a divide, or padding, and then
# runs independent addi.
NAME=ppu_issue_viq_layout
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
