#!/bin/bash
# Local Apple Silicon development build. Never publishes or modifies an installed app.
set -euo pipefail
cd "$(dirname "$0")"
if [[ $# != 0 ]]; then echo "Usage: bash build-release-mac.sh" >&2; exit 2; fi
if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
  echo "请在 Apple Silicon Mac 的原生终端运行。需要 macOS 15 或更高版本。" >&2
  exit 1
fi
# Respect explicitly selected Node/Rust toolchains (including setup-node in CI).
export PATH="$PATH:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin"
for tool in xcrun python3 cargo node npm codesign hdiutil; do
  command -v "$tool" >/dev/null || { echo "缺少 $tool，请先阅读 macOS-Installation-Guide.md" >&2; exit 1; }
done
xcrun --sdk macosx --show-sdk-path >/dev/null
node -e 'if (+process.versions.node.split(".")[0] < 24) process.exit(1)' || { echo "需要 Node.js 24 或更新版本"; exit 1; }
unset GITHUB_SHA CODEX_RELEASE_BUILD TAURI_DEBUG TAURI_SIGNING_PRIVATE_KEY
export VITE_CODEX_FORK=true
export MACOSX_DEPLOYMENT_TARGET=15.0
export CARGO_TARGET_DIR="$PWD/src-tauri/target"
export VOCONLY_SOURCE_REV="$(git rev-parse --short HEAD 2>/dev/null || echo local)"
version="$(awk -F '"' '/^version = "/ {print $2; exit}' src-tauri/Cargo.toml)"
target=aarch64-apple-darwin
out="$CARGO_TARGET_DIR/mac-builds"
mkdir -p "$out"
work="$(mktemp -d "$out/Voconly-$version.XXXXXXXX")"
mkdir -p "$work/image"
app="$work/image/Voconly Personal.app"
dmg="Voconly_${version}_aarch64.dmg"
npm exec --yes --package=pnpm@9.15.9 -- pnpm install --frozen-lockfile
npm run build
node tests/record-shortcuts.mjs
node --test tests/*.mts src/services/*.test.mjs
(
  cd src-tauri
  cargo test --locked --target "$target" -p tauri-plugin-keyhook --lib
  cargo test --locked --target "$target" --bin voconly-tauri voice:: -- --test-threads=1
  cargo test --locked --target "$target" --bin voconly-tauri text_input:: -- --test-threads=1
  cargo test --locked --target "$target" --lib updater::tests
  cargo build --locked --release --target "$target" --features tauri/custom-protocol --bin voconly-tauri
)
python3 release/macos/bundle.py --binary "$CARGO_TARGET_DIR/$target/release/voconly-tauri" "$app"
codesign --force --sign - --timestamp=none --entitlements src-tauri/entitlements.plist "$app"
codesign --verify --deep --strict --verbose=2 "$app"
python3 release/macos/bundle.py --verify "$app"
ln -s /Applications "$work/image/Applications"
hdiutil create -quiet -volname "Voconly Personal" -srcfolder "$work/image" -format UDZO "$work/$dmg"
hdiutil verify "$work/$dmg"
(cd "$work"; shasum -a 256 "$dmg" > "$dmg.sha256"; shasum -a 256 -c "$dmg.sha256")
echo "已生成本机开发版，未公证。$work/$dmg"
