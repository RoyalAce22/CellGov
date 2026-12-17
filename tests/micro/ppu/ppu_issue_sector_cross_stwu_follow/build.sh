#!/bin/bash
# Build the ppu_issue_sector_cross_stwu_follow probe: an stwu whose bytes
# cross from one 32-byte L1 sector into the next, with an instruction
# after it that does not read the register it updates.
NAME=ppu_issue_sector_cross_stwu_follow
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
