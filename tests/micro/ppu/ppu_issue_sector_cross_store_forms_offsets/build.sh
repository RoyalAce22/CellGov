#!/bin/bash
# Build the ppu_issue_sector_cross_store_forms_offsets probe: the update stores
# of the forms probe at the sector offsets it did not time.
NAME=ppu_issue_sector_cross_store_forms_offsets
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
