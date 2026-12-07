#!/bin/sh
# Regenerate the embedded Pascal kernel with LLVM Clang (NVPTX backend).
set -eu
cd "$(dirname "$0")/.."
exec "${CLANG:-clang}" -x cuda --cuda-device-only --cuda-gpu-arch=sm_61 \
    -nocudalib -nocudainc -O2 -S src/gpu/hash.kernel -o src/gpu/hash.ptx
