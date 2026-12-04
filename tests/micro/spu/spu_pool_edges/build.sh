#!/bin/bash
# Build the spu_pool_edges probe (the SPU pool edges of thread-group
# create: an unreadable attribute, the memory-container group types, and
# a finished group's SPUs).
NAME=spu_pool_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
