#!/bin/bash
# Build the ppu_issue_load_cross_class probe: a load that crosses into a
# second line the L2 does not hold, after a load of a line in the first
# or the second line's L2 congruence class.
NAME=ppu_issue_load_cross_class
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
