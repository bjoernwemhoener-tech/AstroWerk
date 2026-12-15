#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F '"' '/^version =/ {print $2; exit}' Cargo.toml)
export MACOSX_DEPLOYMENT_TARGET=14.0
mkdir -p dist
stage=$(mktemp -d "$PWD/dist/package.XXXXXX")
app="$stage/AstroWerk Rust.app"
bin="$app/Contents/MacOS/astrowerk"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
arch=Universal
if [[ ${1:-} == --native ]]; then
    arch=$(uname -m)
    cargo build --release --locked
    cp target/release/astrowerk "$bin"
else
    cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
    lipo -create target/{aarch64,x86_64}-apple-darwin/release/astrowerk -output "$bin"
    archs=$(lipo -archs "$bin")
    if [[ " $archs " != *" arm64 "* || " $archs " != *" x86_64 "* ]]; then
        echo "Missing architecture in Universal build ($archs)" >&2
        exit 1
    fi
fi
python3 packaging/notices.py "$(rustc -vV | awk '/^host:/ {print $2}')"
cp assets/AstroWerk.icns LICENSE dist/THIRD-PARTY.txt "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>astrowerk</string>
<key>CFBundleIconFile</key><string>AstroWerk.icns</string>
<key>CFBundleIdentifier</key><string>io.github.bjoernwemhoener-tech.astrowerk</string>
<key>CFBundleName</key><string>AstroWerk Rust</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>4</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
"$bin" assets/jupiter.jpg "$stage-smoke.tif" planet
test -s "$stage-smoke.tif"
ln -s /Applications "$stage/Applications"
dmg="dist/AstroWerk-$version-macOS-$arch.dmg"
hdiutil create -ov -format UDZO -fs HFS+ -volname "AstroWerk Rust" -srcfolder "$stage" "$dmg"
hdiutil verify "$dmg"
