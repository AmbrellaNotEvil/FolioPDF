#!/bin/bash
set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
cargo build --locked --release
mkdir -p Folio.app/Contents/MacOS
cp target/release/folio Folio.app/Contents/MacOS/Folio
cat >Folio.app/Contents/Info.plist <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Folio</string>
<key>CFBundleIdentifier</key><string>local.folio.scanner</string>
<key>CFBundleName</key><string>Folio</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - Folio.app
echo "Folio.app"
