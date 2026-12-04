#!/bin/bash
# Build the ppu_issue_barrier_forms probe: what a sync of each L form
# costs, and whether a barrier after a store of several store-queue
# entries waits longer than after a store of one, timed with mftb.
NAME=ppu_issue_barrier_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
