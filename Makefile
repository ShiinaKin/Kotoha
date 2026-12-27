.PHONY: mac test test-mac windows-cross icons

mac:
	xcodebuild -project macos/Kotoha.xcodeproj -scheme Kotoha -configuration Release \
	    -destination 'generic/platform=macOS' -derivedDataPath build/Xcode build
	rm -rf build/Kotoha.app
	ditto build/Xcode/Build/Products/Release/Kotoha.app build/Kotoha.app
	touch build/Kotoha.app
	codesign --verify --strict --deep build/Kotoha.app
	file build/Kotoha.app/Contents/MacOS/Kotoha

test:
	cargo test --workspace --locked
	cargo test --manifest-path ui/Cargo.toml --target-dir ui/target --locked

test-mac:
	Scripts/test-mac.sh

windows-cross:
	Scripts/build-windows.sh

icons:
	swift Scripts/Icon.swift
