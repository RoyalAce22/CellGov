#!/bin/bash
# Build the ppu_estimate_specials probe: fres and frsqrte over the special
# operands and a few ordinary ones.
NAME=ppu_estimate_specials
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
