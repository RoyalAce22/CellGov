#!/bin/bash
# Build the ppu_vmx_estimate_edges probe: vrefp, vrsqrtefp, vexptefp
# and vlogefp at the edges the readout leaves open.
NAME=ppu_vmx_estimate_edges
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../common}/build_microtest.sh"
