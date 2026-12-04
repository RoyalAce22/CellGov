#!/bin/bash
# Build the lv2_process_stack_over_max probe: the same queries from a process whose SYS_PROCESS_PARAM declares a 0x101000-byte primary stack, for the stack the kernel gives it.
NAME=lv2_process_stack_over_max
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
