#!/bin/bash
# Build the spu_raw_window_span probe: misaligned PPU stores into and across Raw SPU windows.
NAME=spu_raw_window_span
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
