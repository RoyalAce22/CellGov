#!/bin/bash
# Build the lv2_process_stack_sentinel_128k probe: the same queries from a process whose SYS_PROCESS_PARAM declares the 128 KiB sentinel (0x40) as its primary stack, for the stack the kernel gives it.
NAME=lv2_process_stack_sentinel_128k
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
