#!/bin/bash
# Build the ppu_issue_reload_return probe: whether a line that a touch
# reload will evict stays in the L1 until the reload returns, with up to
# 32 other touch reloads on their way, and which line the reload evicts
# when a hit moves the replacement tree before it returns, timed with
# mftb.
NAME=ppu_issue_reload_return
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
