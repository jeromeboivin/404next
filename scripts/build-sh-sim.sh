#!/bin/sh
# Builds the GDB SuperH simulator (sh-elf-run), the reference for the sh2a differential tests.
#
# usage: scripts/build-sh-sim.sh PREFIX
# Installs PREFIX/bin/sh-elf-run. Downloads gdb-15.2 from ftp.gnu.org and checks its SHA-256.
# Then run the tests with SH2A_TOOLS=PREFIX/bin:<dir of sh4-linux-gnu-as/ld/objdump>.
set -eu
PREFIX=${1:?usage: $0 PREFIX}
VERSION=gdb-15.2
SHA256=83350ccd35b5b5a0cba6b334c41294ea968158c573940904f00b92f76345314d
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

cd "$WORK"
curl -fsSLO "https://ftp.gnu.org/gnu/gdb/$VERSION.tar.xz"
echo "$SHA256  $VERSION.tar.xz" | sha256sum -c -
tar xf "$VERSION.tar.xz"
mkdir build && cd build
# GCC 15 defaults to C23, which the bundled readline does not compile under.
CC="${CC:-gcc} -std=gnu17" "../$VERSION/configure" --target=sh-elf --prefix="$PREFIX" \
    --disable-gdb --disable-gdbserver --disable-binutils --disable-ld --disable-gas \
    --disable-gprof --disable-nls --disable-werror --enable-sim > configure.log
make -j"$(nproc)" > make.log
make install > install.log
echo "installed $PREFIX/bin/sh-elf-run"
