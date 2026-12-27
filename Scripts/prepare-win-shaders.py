#!/usr/bin/env python3
"""Prepare an isolated Windows cross-build, after cargo fetch --locked for ui/.

Upstream GPUI 0.3.0 uses Windows SDK fxc.exe to emit shader model 4.1 bytecode.
For macOS -> gnullvm only, use Windows' system D3DCompile on the same embedded
HLSL at first use. A native Windows build continues to use the unmodified ui/.
No registry files, Rust sources in ui/ or checked-in lockfiles are changed.
"""

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "ui"
OUTPUT = ROOT / "build" / "gpui-windows"
CRATE = "gpui_renderer_d3d11-0.3.0"
DEST = OUTPUT.parent / CRATE
CHECKSUM = "45d177a9bb51b2ce8ec40209b89bee463d9571e4cb6844546ee8455512e07447"

BUILD = r'''    // Kotoha: keep upstream FXC for native builds and explicit precompiled shaders.
    println!("cargo:rustc-check-cfg=cfg(kotoha_runtime_shaders)");
    if cfg!(target_os = "macos")
        && env::var("TARGET").is_ok_and(|t| t.ends_with("-pc-windows-gnullvm"))
        && env::var_os("GPUI_SHADERS_DIR").is_none()
    {
        println!("cargo:rustc-cfg=kotoha_runtime_shaders");
        return;
    }
'''

RENDERER = r'''    // Kotoha: compile GPUI's original source with the same entry points,
    // profiles and optimization level as the upstream /O3 invocation of FXC.
    #[cfg(kotoha_runtime_shaders)]
    fn compile_hlsl(name: &str) -> Result<Box<[u8]>> {
        use std::ffi::CString;
        use windows::core::{PCSTR, s};
        use windows::Win32::Graphics::Direct3D::{
            ID3DBlob, Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3},
        };

        fn contents(blob: &ID3DBlob) -> &[u8] {
            // SAFETY: the COM blob owns this buffer for the lifetime of the borrow.
            unsafe {
                let ptr = blob.GetBufferPointer().cast::<u8>();
                let len = blob.GetBufferSize();
                if ptr.is_null() || len == 0 { return &[]; }
                std::slice::from_raw_parts(ptr, len)
            }
        }

        let (entry, target) = if let Some(module) = name.strip_suffix("_vs") {
            (format!("{module}_vertex"), s!("vs_4_1"))
        } else if let Some(module) = name.strip_suffix("_ps") {
            (format!("{module}_fragment"), s!("ps_4_1"))
        } else {
            anyhow::bail!("Unsupported GPUI shader {name}");
        };
        let entry = CString::new(entry)?;
        let source = include_bytes!("shaders.hlsl");
        let mut bytecode = None;
        let mut diagnostics = None;
        // SAFETY: source, entry and the output slots live through this synchronous call.
        let result = unsafe {
            D3DCompile(
                source.as_ptr().cast(), source.len(), s!("shaders.hlsl"),
                None, None, PCSTR(entry.as_ptr().cast()), target,
                D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut bytecode, Some(&mut diagnostics),
            )
        };
        if let Err(error) = result {
            let log = diagnostics.as_ref().map(contents).unwrap_or_default();
            let message = String::from_utf8_lossy(log);
            anyhow::bail!("D3DCompile({name}) failed: {error} {}", message.trim_end_matches('\0'));
        }
        let bytes = bytecode.as_ref().map(contents).unwrap_or_default();
        anyhow::ensure!(bytes.starts_with(b"DXBC"), "Invalid DXBC for {name}");
        Ok(bytes.into())
    }

    #[cfg(kotoha_runtime_shaders)]
    macro_rules! compiled_shader {
        ($name:literal) => {{
            // Separate cache per shader, shared across all windows and device resets.
            static CACHE: std::sync::OnceLock<Result<Box<[u8]>>> = std::sync::OnceLock::new();
            CACHE.get_or_init(|| compile_hlsl($name)).as_deref()
                .map_err(|error| anyhow::anyhow!("{error:#}"))?
        }};
    }

    #[cfg(not(kotoha_runtime_shaders))]
'''


def replace_once(text, needle, replacement):
    if text.count(needle) != 1:
        raise SystemExit(f"Unexpected GPUI or UI source, cannot patch {needle!r}")
    return text.replace(needle, replacement)


def write(path, text):
    data = text.encode("utf-8")
    if path.is_symlink():
        raise SystemExit(f"Refusing to overwrite a symlink: {path}")
    if not path.exists() or path.read_bytes() != data:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def main():
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    source = next((cargo / "registry/src").glob(f"index.crates.io-*/{CRATE}"), None)
    if source is None:
        raise SystemExit(f"Missing {CRATE}. Run cargo fetch --manifest-path ui/Cargo.toml "
                         "--locked --target x86_64-pc-windows-gnullvm first.")

    # The local path dependency retains its upstream version and dependency graph.
    identity = 'name = "gpui_renderer_d3d11"\nversion = "0.3.0"\n'
    registry = ('source = "registry+https://github.com/rust-lang/crates.io-index"\n'
                f'checksum = "{CHECKSUM}"\n')
    lock = replace_once((UI / "Cargo.lock").read_text(), identity + registry, identity)
    manifest = replace_once((UI / "Cargo.toml").read_text(), '"../core"', '"../../core"')
    manifest += f'''
[[bin]]
name = "kotoha-settings"
path = "../../ui/src/main.rs"

[patch.crates-io]
gpui_renderer_d3d11 = {{ path = "../{CRATE}" }}
'''
    # Update only generated copies. The original crate and its Apache license
    # remain in Cargo's cache. Keep copies of all license notices with the patch.
    for path in [source / "Cargo.toml", source / "build.rs", source / "LICENSE-APACHE",
                 *(source / "src").glob("*")]:
        text = path.read_text(encoding="utf-8")
        if path.name == "Cargo.toml":
            key = '    "Win32_Graphics_Direct3D",'
            text = replace_once(text, key, key + '\n    "Win32_Graphics_Direct3D_Fxc",')
        elif path.name == "build.rs":
            anchor = "    let debug_assertions ="
            text = replace_once(text, anchor, BUILD + anchor)
        elif path.name == "directx_renderer.rs":
            anchor = "    macro_rules! compiled_shader {"
            text = replace_once(text, anchor, RENDERER + anchor)
        write(DEST / path.relative_to(source), text)
    write(OUTPUT / "Cargo.lock", lock)
    write(OUTPUT / "Cargo.toml", manifest)
    print(OUTPUT / "Cargo.toml")


if __name__ == "__main__":
    main()
