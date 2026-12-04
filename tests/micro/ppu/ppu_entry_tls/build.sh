#!/bin/bash
# Build the ppu_entry_tls probe: the registers a PPU thread starts
# with, in an image with a TLS segment. The start file is
# ppu/entry_crt0.S, assembled into
# build/crt0.o so that package_ps3.sh links it in the console variant
# too.
NAME=ppu_entry_tls
CRT0=/src/ppu/entry_crt0.S
CRT0_CFLAGS=-maltivec
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
