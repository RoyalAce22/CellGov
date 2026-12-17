#!/bin/bash
# Build the ppu_issue_derat_access probe: what a load or a store in a
# 4 KB block that the data ERAT does not hold costs, timed with mftb.
NAME=ppu_issue_derat_access
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
