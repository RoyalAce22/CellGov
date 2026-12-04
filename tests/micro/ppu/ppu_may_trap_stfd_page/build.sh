#!/bin/bash
# Build the ppu_may_trap_stfd_page probe: stfd to four bytes below a 64 KiB page boundary, so the doubleword spans two pages.
NAME=ppu_may_trap_stfd_page
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
