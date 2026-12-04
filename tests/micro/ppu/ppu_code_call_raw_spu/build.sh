#!/bin/bash
# Build the ppu_code_call_raw_spu probe: a PPU branch into a Raw SPU's
# local-store window.
NAME=ppu_code_call_raw_spu
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
