#!/bin/bash
# Build the lv1_sc_reservation probe: whether a reservation outlives an sc 1 that returns through rfid, and one that returns through hrfid.
NAME=lv1_sc_reservation
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
