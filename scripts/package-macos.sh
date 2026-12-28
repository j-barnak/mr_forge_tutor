#!/usr/bin/env bash
# Build a self-contained macOS app bundle: the app, its editor (Neovim), an
# icon and an Info.plist, ad-hoc signed.
# Result: dist/MrForgeFire.app and dist/mr-forge-fire-macos-arm64.zip
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
NVIM_VERSION=${NVIM_VERSION:-v0.12.5}
NVIM_ARCH=${NVIM_ARCH:-arm64}          # arm64 or x86_64
APP="$ROOT/dist/MrForgeFire.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)

cargo build --release --manifest-path "$ROOT/Cargo.toml"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "${CARGO_TARGET_DIR:-$ROOT/target}/release/mr_forge_fire" "$APP/Contents/MacOS/"
cp "$ROOT/assets/fonts/"OFL-*.txt "$APP/Contents/Resources/"
cp "$ROOT/scripts/uninstall-macos.sh" "$APP/Contents/Resources/uninstall.sh"

# Neovim's official macOS build, under Contents/Resources (a large non-code
# tree inside Contents/MacOS confuses codesign). editor_binary() in src/nvim.rs
# looks for ../Resources/nvim/bin/nvim relative to the executable.
CACHE="$ROOT/dist/nvim-$NVIM_VERSION-macos-$NVIM_ARCH.tar.gz"
[ -f "$CACHE" ] || curl -fsSL -o "$CACHE" \
  "https://github.com/neovim/neovim/releases/download/$NVIM_VERSION/nvim-macos-$NVIM_ARCH.tar.gz"
mkdir -p "$APP/Contents/Resources/nvim"
tar -xzf "$CACHE" -C "$APP/Contents/Resources/nvim" --strip-components=1

# App icon: build an .icns from the 256x256 logo.
ICONSET=$(mktemp -d)/AppIcon.iconset
mkdir -p "$ICONSET"
for size in 16 32 64 128 256 512; do
  sips -z "$size" "$size"     "$ROOT/assets/logo.png" --out "$ICONSET/icon_${size}x${size}.png"    >/dev/null
  sips -z $((size*2)) $((size*2)) "$ROOT/assets/logo.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Mr. Forge Fire</string>
  <key>CFBundleDisplayName</key><string>Mr. Forge Fire</string>
  <key>CFBundleIdentifier</key><string>dev.jbarnak.mr-forge-fire</string>
  <key>CFBundleExecutable</key><string>mr_forge_fire</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Ad-hoc signatures so Gatekeeper does not report the app as "damaged".
# Sign inside-out: every nested Mach-O first (--deep chokes on Neovim's runtime
# tree), then the main binary, then seal the bundle. This is not a Developer ID
# signature; a downloaded copy still needs
# `xattr -dr com.apple.quarantine MrForgeFire.app` on first run.
while IFS= read -r macho; do
  codesign --force --sign - "$macho"
done < <(find "$APP/Contents/Resources/nvim" -type f -perm +111 -exec sh -c 'file "$1" | grep -q Mach-O' _ {} \; -print)
codesign --force --sign - "$APP/Contents/MacOS/mr_forge_fire"
codesign --force --sign - "$APP"

ZIP="$ROOT/dist/mr-forge-fire-macos-$NVIM_ARCH.zip"
rm -f "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "$ZIP"
