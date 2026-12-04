#!/bin/bash
# Build the ppu_issue_eieio_load_split probe: which part of a loop of a
# store miss, a load and a chain an eieio slows.
NAME=ppu_issue_eieio_load_split
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
