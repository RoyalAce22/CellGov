#!/bin/bash
# Build the ppu_issue_flush_push_window probe: a store to a line after a
# dcbf of the line the L2 held modified and a sync, swept over the addi
# between the sync and the store, and a flush-and-store loop with and
# without a sync after its dcbf run.
NAME=ppu_issue_flush_push_window
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
