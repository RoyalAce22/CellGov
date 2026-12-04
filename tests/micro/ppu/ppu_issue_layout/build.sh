#!/bin/bash
# Build the ppu_issue_layout probe: a timed add chain at
# eight line offsets beside siblings at two line offsets.
NAME=ppu_issue_layout
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
