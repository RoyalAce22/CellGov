#!/bin/bash
# Build the ppu_issue_line_cross_waits probe: what an access whose bytes
# cross into a second line leaves in, or waits for in, that line.
NAME=ppu_issue_line_cross_waits
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
