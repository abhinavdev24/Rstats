#!/bin/bash
# Builds rstats.app. Pass --debug to include the test hooks.
set -euo pipefail
cd "$(dirname "$0")"

if [ "${1:-}" = "--debug" ]; then cargo build; BIN=target/debug/rstats; else cargo build --release; BIN=target/release/rstats; fi

APP="rstats.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/rstats"
[ -f assets/AppIcon.icns ] && cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>rstats</string>
    <key>CFBundleIdentifier</key><string>com.local.rstats</string>
    <key>CFBundleVersion</key><string>0.1</string>
    <key>CFBundleShortVersionString</key><string>0.1</string>
    <key>CFBundleExecutable</key><string>rstats</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSUIElement</key><true/>
    <!-- Memory: pack the heap tightly. Read by macOS when the process starts.
         Keep in step with ALLOCATOR in src/slim.rs. -->
    <key>LSEnvironment</key>
    <dict>
        <key>MallocSpaceEfficient</key><string>1</string>
        <key>MallocMaxMagazines</key><string>1</string>
        <key>LIBDISPATCH_CONTINUATION_ALLOCATOR</key><string>0</string>
    </dict>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

codesign --force --sign - "$APP" 2>/dev/null   # ad-hoc: no Apple Developer account needed
echo "Built $APP"
