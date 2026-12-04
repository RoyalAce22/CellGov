#!/bin/bash
# Build the lv2_process_prio_3072 probe: the priority the primary PPU
# thread runs at when the process declares primary_prio 3072.
NAME=lv2_process_prio_3072
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
