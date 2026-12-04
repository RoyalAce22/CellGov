#!/bin/bash
# Build the ppu_spu_reserved_loads probe: PPU word loads where no Raw SPU or SPU thread is mapped.
NAME=ppu_spu_reserved_loads
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
