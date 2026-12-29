#!/bin/bash
# Build the process_spawn_wait microtest (parent + child ELFs).
#
# The shared driver, common/build_microtest.sh, builds one PPU program,
# so this test keeps its own steps: two programs, the child wrapped as
# an SCE SELF, and a console child. The driver's header holds the
# toolchain requirements and the docker recipe, which apply here too.
set -e

PS3DEV="${PS3DEV:-/usr/local/ps3dev}"
PSL1GHT="${PSL1GHT:-$PS3DEV}"
PPU_PREFIX="powerpc64-ps3-elf"

OUT=/src/build
COMMON="${COMMON:-/src/../../support/common}"
mkdir -p "$OUT"

echo "=== Assembling custom CRT0 ==="
${PPU_PREFIX}-gcc -c -o "$OUT/crt0.o" "$COMMON/crt0.S"

for prog in parent child; do
  echo "=== Linking $prog ==="
  ${PPU_PREFIX}-gcc \
      -nostartfiles \
      -I${PSL1GHT}/ppu/include \
      -I"$COMMON" \
      -L${PSL1GHT}/ppu/lib \
      -O2 -Wall \
      -o "$OUT/$prog.elf" \
      "$OUT/crt0.o" \
      /src/ppu/$prog.c \
      -llv2 -lsysmodule -lrt

  echo "=== Patching TOC and rldicr ($prog) ==="
  python3 "$COMMON/patch_toc.py" \
      "$OUT/$prog.elf" \
      "${PPU_PREFIX}-readelf" \
      "${PPU_PREFIX}-nm"
done

echo "=== Wrapping child.elf as a genuinely SCE-wrapped SELF ==="
# make_self produces an APP-keyed encrypted SELF -- the shape a real
# spawned child arrives in -- so the spawn loader's SCE unwrap path
# is exercised by a real container, not a raw ELF renamed .self.
# (fself's fake-SELF layout has no CTR metadata directory and is not
# in the decrypt path's scope.)
make_self "$OUT/child.elf" "$OUT/child.self"

echo "=== Build complete ==="
ls -la "$OUT"/parent.elf "$OUT"/child.elf "$OUT"/child.self

# The console package carries its own child: the same program built
# with CGOV_PS3_USRDIR, the macro package_ps3.sh gives the parent's
# console relink, so it skips the store to the fixed address 0x10018000:
# no runner reads the child's space on the console. The reference
# child.self above is untouched.
echo "=== Building the console child ==="
mkdir -p "$OUT/ps3_child"
${PPU_PREFIX}-gcc \
    -nostartfiles \
    -I${PSL1GHT}/ppu/include \
    -I"$COMMON" \
    -L${PSL1GHT}/ppu/lib \
    -O2 -Wall \
    -DCGOV_PS3_USRDIR="\"/dev_hdd0/game/${CGOV_PS3_APPID:-CGOV00001}/USRDIR\"" \
    -o "$OUT/ps3_child/child.elf" \
    "$OUT/crt0.o" \
    /src/ppu/child.c \
    -llv2 -lsysmodule -lrt
python3 "$COMMON/patch_toc.py" \
    "$OUT/ps3_child/child.elf" \
    "${PPU_PREFIX}-readelf" \
    "${PPU_PREFIX}-nm"
make_self "$OUT/ps3_child/child.elf" "$OUT/ps3_child/child.self"

bash "$COMMON/package_ps3.sh" process_spawn_wait /src/ppu/parent.c "$OUT/ps3_child/child.self"
