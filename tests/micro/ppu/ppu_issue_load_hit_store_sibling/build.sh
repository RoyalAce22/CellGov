#!/bin/bash
# Build the ppu_issue_load_hit_store_sibling probe: timed PPU chains,
# with loads that hit the store queue, beside a sibling thread.
NAME=ppu_issue_load_hit_store_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
