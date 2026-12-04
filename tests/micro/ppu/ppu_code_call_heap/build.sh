#!/bin/bash
# Build the ppu_code_call_heap probe: a call into a sys_memory_allocate page that holds li r3,1; blr.
NAME=ppu_code_call_heap
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
