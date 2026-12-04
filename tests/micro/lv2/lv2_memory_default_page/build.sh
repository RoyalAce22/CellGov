#!/bin/bash
# Build the lv2_memory_default_page probe: where a sys_memory_allocate block naming no page size lands.
NAME=lv2_memory_default_page
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
