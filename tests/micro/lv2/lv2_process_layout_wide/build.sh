#!/bin/bash
# Build the lv2_process_layout_wide probe: where the system places TLS, firmware PRX segments and the first user-memory blocks, for an image whose 6 MiB of zero-filled data ends past 0x10400000.
NAME=lv2_process_layout_wide
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
