#!/bin/bash
# Build the spu_group_limits probe: the SPU pool limits sys_spu_initialize
# sets and the refusals sys_spu_thread_group_create answers against them.
NAME=spu_group_limits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
