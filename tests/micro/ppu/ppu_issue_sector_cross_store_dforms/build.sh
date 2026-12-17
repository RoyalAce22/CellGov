#!/bin/bash
# Build the ppu_issue_sector_cross_store_dforms probe: D-form, X-form and
# update stores whose bytes cross from one 32-byte L1 sector into the
# next, each at the same offsets.
NAME=ppu_issue_sector_cross_store_dforms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
