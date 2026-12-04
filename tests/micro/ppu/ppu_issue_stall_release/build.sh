#!/bin/bash
# Build the ppu_issue_stall_release probe: a store reloaded from the store
# queue, and divides beside independent loads, beside a stalling sibling
# thread.
NAME=ppu_issue_stall_release
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
