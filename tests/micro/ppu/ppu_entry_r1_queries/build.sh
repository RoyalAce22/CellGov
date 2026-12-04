#!/bin/bash
# Build the ppu_entry_r1_queries probe: lv2_process_queries with the r1
# the main thread starts with recorded as well. The start file is ppu/entry_crt0.S, assembled into
# build/crt0.o so that package_ps3.sh links it in the console variant
# too.
NAME=ppu_entry_r1_queries
CRT0=/src/ppu/entry_crt0.S
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
