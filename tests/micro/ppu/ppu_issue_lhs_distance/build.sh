#!/bin/bash
# Build the ppu_issue_lhs_distance probe: how far apart a store and a
# load of the same bytes must be before the load stops waiting for the
# store, timed with mftb.
NAME=ppu_issue_lhs_distance
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
