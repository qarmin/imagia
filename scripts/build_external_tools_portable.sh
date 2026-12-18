#!/usr/bin/env bash
# Builds the external comparison programs that apt packages in the wrong version (OpenJPH master, libjpeg-turbo 3, zstd) with zig cc against glibc 2.28
# into tmp/tools/portable/bin and packs them as tmp/tools/imagia-external-tools-<arch>.tar.zst (the nightly release job publishes that file).
# Usage: scripts/build_external_tools_portable.sh [x86_64|aarch64]
set -euo pipefail
cd "$(dirname "$0")/.."
arch="${1:-x86_64}"
glibc=2.28
root="$PWD/tmp/tools/portable-$arch"
src="$PWD/tmp/tools/portable-src"
rm -rf "$root"
mkdir -p "$root/bin" "$root/wrap" "$src"

target="$arch-linux-gnu.$glibc"
for t in cc c++ ar ranlib; do
    case $t in
        cc | c++) body="exec zig $t -target $target \"\$@\"" ;;
        *) body="exec zig $t \"\$@\"" ;;
    esac
    printf '#!/bin/sh\n%s\n' "$body" > "$root/wrap/zig-$t"
    chmod +x "$root/wrap/zig-$t"
done
export CC="$root/wrap/zig-cc" CXX="$root/wrap/zig-c++" AR="$root/wrap/zig-ar" RANLIB="$root/wrap/zig-ranlib"
cmake_args=(-DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER="$CC" -DCMAKE_CXX_COMPILER="$CXX" -DCMAKE_AR="$AR" -DCMAKE_RANLIB="$RANLIB"
    -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR="$arch")

fetch() { # name url-or-git ref
    [ -d "$src/$1" ] || git clone -q --depth 1 ${3:+--branch "$3"} "$2" "$src/$1"
}

fetch openjph https://github.com/aous72/OpenJPH
cmake -S "$src/openjph" -B "$root/build-openjph" "${cmake_args[@]}" -DOJPH_BUILD_TESTS=OFF -DBUILD_SHARED_LIBS=OFF -DCMAKE_EXE_LINKER_FLAGS=-static-libstdc++ > /dev/null
cmake --build "$root/build-openjph" -j"$(nproc)" --target ojph_expand ojph_compress
cp "$root/build-openjph/src/apps/ojph_expand/ojph_expand" "$root/build-openjph/src/apps/ojph_compress/ojph_compress" "$root/bin/"

fetch libjpeg-turbo https://github.com/libjpeg-turbo/libjpeg-turbo 3.2.1
cmake -S "$src/libjpeg-turbo" -B "$root/build-ljt" "${cmake_args[@]}" -DENABLE_SHARED=OFF -DWITH_JAVA=OFF -DWITH_TESTS=OFF > /dev/null
cmake --build "$root/build-ljt" -j"$(nproc)"
cp "$root/build-ljt/cjpeg-static" "$root/bin/cjpeg"
cp "$root/build-ljt/djpeg-static" "$root/bin/djpeg"
cp "$root/build-ljt/jpegtran-static" "$root/bin/jpegtran"

fetch zstd https://github.com/facebook/zstd v1.5.7
cmake -S "$src/zstd/build/cmake" -B "$root/build-zstd" "${cmake_args[@]}" -DZSTD_BUILD_TESTS=OFF -DZSTD_BUILD_SHARED=OFF -DZSTD_BUILD_STATIC=ON -DZSTD_BUILD_PROGRAMS=ON > /dev/null
cmake --build "$root/build-zstd" -j"$(nproc)"
cp "$root/build-zstd/programs/zstd" "$root/bin/"

strip "$root"/bin/* 2> /dev/null || true
for f in "$root"/bin/*; do
    newest=$(objdump -T "$f" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
    echo "$(basename "$f"): needs ${newest:-no glibc symbols}"
done
tar -C "$root" -cf - bin | zstd -19 -T0 -q -o "$PWD/tmp/tools/imagia-external-tools-$arch.tar.zst" -f
ls -l "$PWD/tmp/tools/imagia-external-tools-$arch.tar.zst"
