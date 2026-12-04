#!/bin/bash
# Build the lv2_process_stack_sentinel probe: the same queries from a process whose SYS_PROCESS_PARAM declares the 32 KiB sentinel (0x10) as its primary stack, for the stack the kernel gives it.
NAME=lv2_process_stack_sentinel
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
