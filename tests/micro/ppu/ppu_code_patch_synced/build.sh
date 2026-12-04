#!/bin/bash
# Build the ppu_code_patch_synced probe: a store over an instruction in its own text, the instruction-modification sequence, then a call.
NAME=ppu_code_patch_synced
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
