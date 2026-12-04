#!/bin/bash
# Build the lv2_memory_1m_area probe: where 1 MiB-page sys_memory_allocate blocks land.
NAME=lv2_memory_1m_area
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
