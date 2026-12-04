#!/bin/bash
# Build the spurs_initialize probe: a SPURS instance initialized and
# finalized through the firmware cellSpurs library.
NAME=spurs_initialize
PPU_LIBS=-lspurs
. "${COMMON:-/src/../common}/build_microtest.sh"
