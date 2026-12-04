#!/bin/bash
# Build the ppu_issue_viq_depth probe: a timed loop beside a sibling
# thread of dependent fdiv and then independent addi each round.
NAME=ppu_issue_viq_depth
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
