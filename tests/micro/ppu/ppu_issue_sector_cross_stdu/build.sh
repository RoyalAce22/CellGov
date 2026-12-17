#!/bin/bash
# Build the ppu_issue_sector_cross_stdu probe: stdu and std stores whose
# bytes cross from one 32-byte L1 sector into the next.
NAME=ppu_issue_sector_cross_stdu
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
