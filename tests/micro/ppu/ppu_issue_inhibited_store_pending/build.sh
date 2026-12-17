#!/bin/bash
# Build the ppu_issue_inhibited_store_pending probe: how long a sync waits
# for a caching-inhibited store that a caching-inhibited load holds, and
# for one on an idle bus, and what a store costs after a load whose
# translation a touch loaded, timed with mftb.
NAME=ppu_issue_inhibited_store_pending
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
