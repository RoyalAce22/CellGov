#!/bin/bash
# Build the lv2_process_layout probe: where the system places TLS, firmware PRX segments and the first user-memory blocks, for an image that ends near 0x10020000.
NAME=lv2_process_layout
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
