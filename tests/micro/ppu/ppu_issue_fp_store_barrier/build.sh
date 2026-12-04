#!/bin/bash
# Build the ppu_issue_fp_store_barrier probe: what a barrier costs after
# a single-precision store against a double-precision one, timed with
# mftb.
NAME=ppu_issue_fp_store_barrier
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
