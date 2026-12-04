#!/bin/bash
# Build the ppu_code_patch_unsynced probe: a store over a run instruction in its own text, dcbst and sync only, then a call.
NAME=ppu_code_patch_unsynced
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
