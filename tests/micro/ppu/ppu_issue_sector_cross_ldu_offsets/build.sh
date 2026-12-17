#!/bin/bash
# Build the ppu_issue_sector_cross_ldu_offsets probe: ld and ldu loads whose
# word halves cross from one 32-byte L1 sector into the next.
NAME=ppu_issue_sector_cross_ldu_offsets
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
