#!/bin/bash
# Build the ppu_exception_seen_mtmsrd probe: mtmsrd r3 (a Book III instruction) in a child thread.
NAME=ppu_exception_seen_mtmsrd
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
