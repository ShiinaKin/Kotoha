#!/bin/bash
# Cross-build on an Apple Silicon Mac with rustup and LLVM-MinGW on PATH.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fetch --manifest-path ui/Cargo.toml --locked \
    --target x86_64-pc-windows-gnullvm \
    --target aarch64-pc-windows-gnullvm
python3 Scripts/prepare-win-shaders.py

for cpu in x86_64 aarch64; do
    target="$cpu-pc-windows-gnullvm"
    name="x64"
    if [[ "$cpu" == "aarch64" ]]; then name=ARM64; fi
    export WINDRES="$cpu-w64-mingw32-windres"
    command -v "$WINDRES" >/dev/null
    linker="$cpu-w64-mingw32-clang"
    cxx="$cpu-w64-mingw32-clang++"
    ar="$cpu-w64-mingw32-ar"
    if ! command -v "$ar" >/dev/null; then ar=llvm-ar; fi
    command -v "$linker" >/dev/null
    command -v "$cxx" >/dev/null
    command -v "$ar" >/dev/null
    key="$(printf '%s' "$target" | tr '[:lower:]-' '[:upper:]_')"

    # Build the GPUI settings helper first and bind its SHA-256 digest into Kotoha.exe
    # so the resident tray host verifies helper integrity before spawning it.
    env "CARGO_TARGET_${key}_LINKER=$linker" \
        "CC_${cpu}_pc_windows_gnullvm=$linker" \
        "CXX_${cpu}_pc_windows_gnullvm=$cxx" \
        "AR_${cpu}_pc_windows_gnullvm=$ar" \
        cargo build --manifest-path build/gpui-windows/Cargo.toml --release --locked \
        --target "$target" --target-dir ui/target-win
    helper_bin="ui/target-win/$target/release/kotoha-settings.exe"
    helper_sha256="$(shasum -a 256 "$helper_bin" | awk '{print $1}')"

    env "CARGO_TARGET_${key}_LINKER=$linker" \
        "KOTOHA_SETTINGS_SHA256=$helper_sha256" \
        cargo build --release --locked --target "$target" \
        --target-dir target -p kotoha-windows

    mkdir -p "build/Windows-$name"
    cp "target/$target/release/Kotoha.exe" "build/Windows-$name/Kotoha.exe"
    cp "$helper_bin" "build/Windows-$name/kotoha-settings.exe"
done
