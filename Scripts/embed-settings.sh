#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.cargo/bin"
export MACOSX_DEPLOYMENT_TARGET=13.0
helper="$1/Kotoha Settings.app"
cargo build --locked --release --manifest-path ui/Cargo.toml --target-dir ui/target
mkdir -p "$helper/Contents/MacOS" "$helper/Contents/Resources"
cp macos/Resources/Settings-Info.plist "$helper/Contents/Info.plist"
cp macos/Resources/Kotoha.icns "$helper/Contents/Resources/"
cp ui/target/release/kotoha-settings "$helper/Contents/MacOS/"
codesign --force --options runtime --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" "$helper"
