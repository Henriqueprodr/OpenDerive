#!/bin/sh
# Builds OpenDerive.app (release) next to this script.
#   sh bundle.sh               build for this Mac's architecture
#   sh bundle.sh --universal   build one app for Apple silicon and Intel
# The app is signed ad hoc. To sign with your own certificate, set CODESIGN_IDENTITY
# (for example in your shell profile): CODESIGN_IDENTITY="Developer ID Application: …" sh bundle.sh
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET=11.0

command -v cargo >/dev/null 2>&1 || { echo "bundle.sh: cargo not found. Install Rust from https://rustup.rs and try again." >&2; exit 1; }
for tool in sips iconutil codesign; do
  command -v $tool >/dev/null 2>&1 || { echo "bundle.sh: $tool not found. Install the Xcode command line tools: xcode-select --install" >&2; exit 1; }
done

NAME=OpenDerive
BIN_NAME=openderive
ID=io.github.henriqueprodr.openderive
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)

if [ "$1" = "--universal" ]; then
  command -v rustup >/dev/null 2>&1 || { echo "bundle.sh: --universal needs rustup (https://rustup.rs)." >&2; exit 1; }
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  mkdir -p target/universal
  lipo -create -output target/universal/$BIN_NAME \
    target/aarch64-apple-darwin/release/$BIN_NAME target/x86_64-apple-darwin/release/$BIN_NAME
  BIN=target/universal/$BIN_NAME
else
  cargo build --release
  BIN=target/release/$BIN_NAME
fi

ICONSET=build/$NAME.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s*2)); sips -z $d $d assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o build/$NAME.icns

APP=$NAME.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/$NAME"
cp build/$NAME.icns "$APP/Contents/Resources/$NAME.icns"
cat > "$APP/Contents/Info.plist" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$NAME</string>
<key>CFBundleDisplayName</key><string>$NAME</string>
<key>CFBundleIdentifier</key><string>$ID</string>
<key>CFBundleExecutable</key><string>$NAME</string>
<key>CFBundleIconFile</key><string>$NAME</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSApplicationCategoryType</key><string>public.app-category.education</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHumanReadableCopyright</key><string>MIT licence. An unofficial rebuild inspired by Derive; not affiliated with it.</string>
</dict></plist>
PL
codesign --force --sign "${CODESIGN_IDENTITY:--}" "$APP" >/dev/null 2>&1 || echo "bundle.sh: codesign failed; the app is unsigned." >&2
echo "Built $APP ($VERSION)"
