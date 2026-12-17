#!/bin/bash
# Build the ppu_issue_derat_store_drain probe: when an mfvscr or an mffs
# after a store that misses the data ERAT issues, timed with mftb.
NAME=ppu_issue_derat_store_drain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
