#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --locked -p kotoha-core --target-dir target
mkdir -p build
sources=()
for f in macos/Sources/Kotoha/*.swift; do
    if [[ "${f##*/}" != KotohaApp.swift ]]; then sources+=("$f"); fi
done
xcrun swiftc -swift-version 5 -target arm64-apple-macos13 -warnings-as-errors \
    -module-cache-path build/SwiftModuleCache -import-objc-header core/include/kotoha.h \
    "${sources[@]}" macos/Tests/KotohaTests/TestMain.swift target/release/libkotoha_core.a \
    -o build/KotohaTests
build/KotohaTests "$@"
