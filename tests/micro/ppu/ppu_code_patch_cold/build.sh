#!/bin/bash
# Build the ppu_code_patch_cold probe: a store over an unrun instruction in its own text, dcbst and sync only, then a call.
NAME=ppu_code_patch_cold
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
