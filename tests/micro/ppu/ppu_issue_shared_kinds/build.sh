#!/bin/bash
# Build the ppu_issue_shared_kinds probe: timed store-miss runs and bare
# syncs beside a sibling thread that runs one kind of L2 work.
NAME=ppu_issue_shared_kinds
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
