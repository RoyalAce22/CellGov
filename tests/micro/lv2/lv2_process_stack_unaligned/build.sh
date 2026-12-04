#!/bin/bash
# Build the lv2_process_stack_unaligned probe: the same queries from a process whose SYS_PROCESS_PARAM declares a 0x11800-byte primary stack, for the stack the kernel gives it.
NAME=lv2_process_stack_unaligned
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
