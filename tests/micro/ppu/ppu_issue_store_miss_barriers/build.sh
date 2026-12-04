#!/bin/bash
# Build the ppu_issue_store_miss_barriers probe: whether an lwsync, an
# isync or a sync after a store to a flushed line waits for the line.
NAME=ppu_issue_store_miss_barriers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
