#!/bin/bash
# Build the lv2_ppu_thread_joinable probe: what the JOINABLE flag of _sys_ppu_thread_create changes.
NAME=lv2_ppu_thread_joinable
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
