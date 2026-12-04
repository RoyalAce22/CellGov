#!/bin/bash
# Build the ppu_reservation_lv2 probe: whether LV2 keeps a reservation
# across a system call and across a context switch.
NAME=ppu_reservation_lv2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
