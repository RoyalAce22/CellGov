#!/bin/bash
# Build the ppu_fcmp_status probe: what fcmpu and fcmpo write to a CR
# field and to the FPSCR.
NAME=ppu_fcmp_status
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
