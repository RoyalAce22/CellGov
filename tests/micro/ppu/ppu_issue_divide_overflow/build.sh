#!/bin/bash
# Build the ppu_issue_divide_overflow probe: timed PPU signed divide
# chains on their overflow cases beside non-overflow controls.
NAME=ppu_issue_divide_overflow
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
