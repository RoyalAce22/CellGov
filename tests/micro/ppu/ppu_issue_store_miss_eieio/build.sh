#!/bin/bash
# Build the ppu_issue_store_miss_eieio probe: whether an eieio after a
# store to a flushed line waits for the line.
NAME=ppu_issue_store_miss_eieio
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
