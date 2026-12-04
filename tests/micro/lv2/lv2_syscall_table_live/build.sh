#!/bin/bash
# Build the lv2_syscall_table_live probe: the running kernel's syscall
# dispatch table, read through the CFW's lv2 peek.
NAME=lv2_syscall_table_live
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
