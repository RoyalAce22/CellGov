#!/bin/bash
# Build the ppu_may_trap_lwz_page probe: lwz from two bytes below a 64 KiB page boundary, so the word spans two pages.
NAME=ppu_may_trap_lwz_page
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
