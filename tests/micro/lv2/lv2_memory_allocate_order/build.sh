#!/bin/bash
# Build the lv2_memory_allocate_order probe: which refusal sys_memory_allocate gives a size that is both unaligned and too large.
NAME=lv2_memory_allocate_order
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
