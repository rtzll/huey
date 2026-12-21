#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release --features record
app=target/Huey.app
contents="$app/Contents"
icons=target/Huey.iconset
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons"
cp target/release/huey "$contents/MacOS/huey.new"
mv -f "$contents/MacOS/huey.new" "$contents/MacOS/huey"
for size in 16 32 128 256 512; do
    rsvg-convert -w "$size" assets/icon.svg -o "$icons/icon_${size}x${size}.png"
    rsvg-convert -w "$((2*size))" assets/icon.svg -o "$icons/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$icons" -o "$contents/Resources/Huey.icns"
cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
 <key>CFBundleName</key><string>Huey</string>
 <key>CFBundleExecutable</key><string>huey</string>
 <key>CFBundleIdentifier</key><string>com.christianrotzoll.huey</string>
 <key>CFBundleIconFile</key><string>Huey.icns</string>
 <key>CFBundlePackageType</key><string>APPL</string>
 <key>CFBundleShortVersionString</key><string>0.1.0</string>
 <key>CFBundleVersion</key><string>1</string>
 <key>NSHighResolutionCapable</key><true/>
 <key>LSUIElement</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
