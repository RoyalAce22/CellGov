#!/bin/bash
# Build the lv2_syscall_bound probe: what sc answers for an r11 at and
# past the end of the syscall dispatch table.
NAME=lv2_syscall_bound
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
