#!/bin/bash
# Build the ppu_may_trap_lfd_page probe: lfd from four bytes below a 64 KiB page boundary, so the doubleword spans two pages.
NAME=ppu_may_trap_lfd_page
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
