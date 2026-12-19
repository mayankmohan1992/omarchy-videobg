#!/usr/bin/env bash
# Rebuild the three shipped helper copies from helper/ with a portable
# generic x86-64 baseline (AVX/AVX2 in other components are runtime-detected).
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTFLAGS="${RUSTFLAGS:--C target-cpu=x86-64}"
cargo build --release --locked --manifest-path helper/Cargo.toml
for n in videobg youtube stream; do
  install -m755 helper/target/release/videobg-helper "bin/$n"
done
sha256sum bin/videobg bin/youtube bin/stream
