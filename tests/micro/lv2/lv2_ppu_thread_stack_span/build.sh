#!/bin/bash
# Build the lv2_ppu_thread_stack_span probe: twenty 1 MiB child-thread
# stacks held at once, and where the next one goes after all are joined.
NAME=lv2_ppu_thread_stack_span
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
