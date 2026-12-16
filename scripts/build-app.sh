#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/AgentDiet.app"

echo "==> 1. Building Rust CLI & MCP core (release)..."
(cd "$ROOT_DIR" && cargo build --release)

echo "==> 2. Building SwiftUI MenuBar shell (release)..."
(cd "$ROOT_DIR/apps/AgentDietMenuBar" && swift build -c release)

echo "==> 3. Bundling $APP_DIR..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT_DIR/apps/AgentDietMenuBar/.build/release/AgentDietMenuBar" "$APP_DIR/Contents/MacOS/AgentDietMenuBar"
cp "$ROOT_DIR/target/release/agentdiet" "$APP_DIR/Contents/Resources/agentdiet"
chmod +x "$APP_DIR/Contents/MacOS/AgentDietMenuBar" "$APP_DIR/Contents/Resources/agentdiet"

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>AgentDietMenuBar</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.weili6685.AgentDiet</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>AgentDiet</string>
    <key>CFBundleDisplayName</key>
    <string>AgentDiet</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.2.0</string>
    <key>CFBundleVersion</key>
    <string>2</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

# Ad-hoc local codesign so macOS Gatekeeper runs cleanly on local machine
codesign --force --deep --sign - "$APP_DIR" >/dev/null 2>&1 || true

echo "==> Done! App bundle created at: $APP_DIR"
echo "    Launch live:  open \"$APP_DIR\""
echo "    Launch demo:  AGENTDIET_DEMO=1 \"$APP_DIR/Contents/MacOS/AgentDietMenuBar\""

if [[ "${1:-}" == "--dmg" ]]; then
    DMG_PATH="$DIST_DIR/AgentDiet-macOS.dmg"
    rm -f "$DMG_PATH"
    echo "==> 4. Creating DMG at $DMG_PATH..."
    hdiutil create -volname "AgentDiet" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
    echo "==> DMG ready: $DMG_PATH"
fi
