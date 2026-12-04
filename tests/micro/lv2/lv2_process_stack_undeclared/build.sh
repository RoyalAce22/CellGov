#!/bin/bash
# Build the lv2_process_stack_undeclared probe: the same queries from a process whose SYS_PROCESS_PARAM declares no SYS_PROCESS_PARAM at all, for the stack the kernel gives it.
NAME=lv2_process_stack_undeclared
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
