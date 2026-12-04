#!/bin/bash
# Build the ppu_fp_enabled_fres probe: what fres writes under OE and UE
# when its estimate overflows or is tiny.
NAME=ppu_fp_enabled_fres
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
