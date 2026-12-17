#!/bin/bash
# Build the ppu_issue_store_cross_class probe: a store that crosses into a
# second line the L2 does not hold, beside a store to a line of the first
# or the second line's L2 congruence class.
NAME=ppu_issue_store_cross_class
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
