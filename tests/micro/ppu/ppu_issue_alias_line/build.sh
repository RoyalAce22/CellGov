#!/bin/bash
# Build the ppu_issue_alias_line probe: the cost of a load through a
# second effective address of a line the data cache holds.
NAME=ppu_issue_alias_line
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
