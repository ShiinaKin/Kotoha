# Kotoha

**Kotoha** is a lightweight, cross-platform global shortcut switcher for keyboard layouts and input methods, inspired by and built as a modern successor to **[Kawa](https://github.com/noraesae/kawa)**.

While Kawa pioneered dedicated per-input-source shortcuts on macOS, its upstream release remained an Intel-only (`x86_64`) macOS binary. Kotoha brings that instant, deterministic input-switching workflow natively to **macOS on Apple Silicon (`arm64`, macOS 13+)** and **Windows (`x64` and `ARM64`)**, complete with automatic Kawa preference migration.

## Highlights

- **Deterministic Input Switching**: Bind a dedicated global shortcut (such as `⇧⌘E`, `⇧⌘C`, `⇧⌘J` on macOS or `Ctrl+Alt+Shift+E/C/J` on Windows) to jump directly to a target keyboard layout or IME instead of cycling through ambiguous toggle keys.
- **Seamless Kawa Migration (macOS)**: Automatically imports existing shortcuts from `net.noraesae.Kawa` on first launch without altering Kawa's preferences. If Kawa is still running, Kotoha defers conflicting hotkeys and activates them automatically as soon as Kawa quits.
- **Zero Idle UI Footprint**: Background hosts use only native OS APIs (AppKit + Carbon `RegisterEventHotKey` / `TISInputSource` on macOS; pure Win32 system DLLs on Windows). The cross-platform settings window (`kotoha-settings`, powered by [`gpui-kit`](https://github.com/longbridge/gpui-kit)) runs on demand as a helper process and exits immediately when closed.
- **Native macOS Menu Bar Integration**:
  - Monochrome vector template status item (`isTemplate`) with persistent position (`autosaveName`), `⌘`-drag removal sync, and an optional active input-source badge (`A`, `拼`, `あ`, etc.).
  - Standard macOS application menu bar (`Kotoha` and `Window` menus with `⌘R`, `⌘H`, `⌘M`, `⌘W`, `⌘Q`) while Settings is open, automatically suspended during shortcut capture so `⌘`-based chords can be recorded freely.
  - Built-in native SwiftUI fallback window accessible via `⌥⌘,` (`Option` + `Settings…`).
- **Multilingual (`en` / `zh-Hans` / `ja`) & Adaptive Theme**: Follows the operating system language (`Auto`) and appearance (`Auto` Light/Dark) by default, with live switching between **English**, **简体中文**, **日本語** and **Auto / Light / Dark** themes.

## Repository Structure

- **`core/` (`kotoha-core`)**: Shared Rust core library (`rlib` + C FFI `staticlib`, header at `core/include/kotoha.h`) handling virtual-key normalization, modifier rules, localized diagnostics, and configuration parsing.
- **`ui/` (`kotoha-settings`)**: Compact, native-styled settings UI built with `gpui-kit 1.1.0`. Communicates with the tray/menu-bar host over an inherited `stdin`/`stdout` TSV pipe (`ui/PROTOCOL.md`) with no sockets or filesystem IPC.
- **`macos/`**: Native Swift host (`Kotoha.app`) embedding `Contents/Helpers/Kotoha Settings.app`.
- **`windows/` (`kotoha-windows`)**: Lightweight Win32 tray host (`Kotoha.exe`). Launches `kotoha-settings.exe` (Direct3D 11) when present alongside the executable, while retaining a native Win32 shortcut recorder dialog, tray language switcher, and `%APPDATA%\Kotoha\shortcuts.txt` text-config workflow.

## Build & Test

Common build and verification targets are provided in the root `Makefile`:

```bash
# Build and verify the macOS release app bundle (outputs to build/Kotoha.app)
make mac

# Run all Rust unit tests (kotoha-core, kotoha-windows, kotoha-settings)
make test

# Run macOS Swift <-> Rust FFI, legacy Kawa migration, and layout tests
# (supports optional --inspect, --preview, and --live flags via Scripts/test-mac.sh)
make test-mac

# Cross-compile Windows x64 and ARM64 binaries from Apple Silicon macOS
# (requires rustup Windows gnullvm targets and LLVM-MinGW on PATH)
make windows-cross

# Regenerate macOS (.icns) and Windows (.ico / tray.png) icon assets
make icons
```

### Build Outputs

- **macOS (`arm64`)**: `build/Kotoha.app` (embeds `Contents/Helpers/Kotoha Settings.app`)
- **Windows (`x64`)**: `build/Windows-x64/Kotoha.exe` and `build/Windows-x64/kotoha-settings.exe` (keep in the same folder)
- **Windows (`ARM64`)**: `build/Windows-ARM64/Kotoha.exe` and `build/Windows-ARM64/kotoha-settings.exe` (keep in the same folder)

## Configuration Format

Bindings use a shared UTF-8 line format (`source_id = Shortcut`). Lines starting with `#` are comments, and an empty right-hand side disables the shortcut for that source:

```ini
# macOS input source IDs
com.apple.keylayout.ABC = Shift+Win+E
com.apple.inputmethod.SCIM.ITABC = Shift+Win+C
com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese = Shift+Win+J

# Windows 8-digit hexadecimal HKL IDs (%APPDATA%\Kotoha\shortcuts.txt)
04090409 = Ctrl+Alt+Shift+E
E0010804 = Ctrl+Alt+Shift+C
04110411 = Ctrl+Alt+Shift+J
```

On Windows, UI language (`auto`, `en`, `zh-Hans`, `ja`) and theme (`auto`, `light`, `dark`) preferences are persisted alongside `shortcuts.txt` in `%APPDATA%\Kotoha\settings.txt`.
