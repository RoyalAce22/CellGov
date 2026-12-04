#!/bin/bash
# Build the ppu_code_call_stack probe: a call into a stack buffer that holds li r3,1; blr.
NAME=ppu_code_call_stack
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
