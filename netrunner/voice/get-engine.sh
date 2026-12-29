#!/usr/bin/env bash
set -euo pipefail
[ $# -eq 0 ] || [ $# -eq 2 ] || { echo "two archives or none" >&2; exit 2; }
have=()
[ $# -eq 0 ] || have=("$(realpath "$1")" "$(realpath "$2")")
cd "$(dirname "$0")"
names=(qwentts.cpp ggml)
commits=(f7e9ad57e01b2fb6a3f55785d683e09a19cc0153 9b044a1dabb929ba14444fab3fdff5ddebe067ee)
sums=(baf66a8bd6ce788ead94acef1dff6665526a9df34daea64fc3e93b0f3fd14e08 a63d9394bab9cb15bdf8a1be55080e12a01e70b05342bc16c282e248da7c976d)
tmp=$(realpath "$(mktemp -d ./tmp.XXXXXX)")
trap 'rm -rf "$tmp"' EXIT
for i in 0 1; do
  if [ $# -gt 0 ]; then cp "${have[$i]}" "$tmp/$i.tar.gz"
  else curl -fL --retry 3 -o "$tmp/$i.tar.gz" "https://codeload.github.com/ServeurpersoCom/${names[$i]}/tar.gz/${commits[$i]}"; fi
  gzip -dc "$tmp/$i.tar.gz" > "$tmp/$i.tar"
  echo "${sums[$i]}  $tmp/$i.tar" | sha256sum -c -
  tar -xf "$tmp/$i.tar" -C "$tmp"
done
src=$tmp/${names[0]}-${commits[0]}
rm -rf "$src/ggml"
mv "$tmp/${names[1]}-${commits[1]}" "$src/ggml"
patch -d "$src" -p1 --no-backup-if-mismatch < engine.patch
export GIT_DIR=/dev/null
cmake -S "$src" -B "$tmp/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DQWEN_SHARED=ON -DGGML_VULKAN=ON -DGGML_{NATIVE,SSE42,AVX,AVX2,BMI2,FMA,F16C,OPENMP,CCACHE,LLAMAFILE}=OFF \
  -DCMAKE_C_FLAGS="-ffile-prefix-map=$tmp=." -DCMAKE_CXX_FLAGS="-ffile-prefix-map=$tmp=." \
  -DCMAKE_SHARED_LINKER_FLAGS="-Wl,--exclude-libs,ALL -Wl,-z,defs"
cmake --build "$tmp/build" --target qwen -j "${JOBS:-4}"
mkdir "$tmp/out"
cp "$tmp/build/libqwen.so" "$tmp/out/libnr-voice4.so"
strip --strip-unneeded "$tmp/out/libnr-voice4.so"
cp "$src/LICENSE" "$tmp/out/LICENSE-qwentts.cpp"
cp "$src/ggml/LICENSE" "$tmp/out/LICENSE-ggml"
cp -r NOTICE licences "$tmp/out"
rm -rf qwentts
mv "$tmp/out" qwentts
ls -l "$PWD/qwentts"
