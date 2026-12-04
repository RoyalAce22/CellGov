#!/bin/bash
# Build the ppu_code_patch_class probe: a word-atomic swap of ori 0,0,0 for a branch in its own text, no sequence, then a call.
NAME=ppu_code_patch_class
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
