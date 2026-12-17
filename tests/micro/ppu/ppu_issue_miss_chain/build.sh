#!/bin/bash
# Build the ppu_issue_miss_chain probe: where a GPR result reaches the
# address of a load or a store, and what a chain of loads that miss the
# L1 and hit the L2 costs a link by the L1 sets it uses and by the
# distance from a load to the add that uses its result, timed with mftb.
NAME=ppu_issue_miss_chain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
