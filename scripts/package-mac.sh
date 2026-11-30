#!/bin/sh
# macOS 打包：release 编译三个程序，收进 dist/Knowledge Engine.app（假设已 cargo build --release、已 fetch-pdfium-mac.sh），
# 用 ad-hoc 签名（不用付费开发者账号；别的 Mac 上第一次要右键 → 打开），再打成 zip。
# 程序旁边放 kb-mcp 和 kb（kb-ai 找 kb-mcp 就是 exe 旁边）；PDFium 放 Contents/Frameworks（kb-app books.rs 会找那里）；
# 主题等 assets 已经编进程序，不再放磁盘上一份。
set -eu
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}/release"
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
app="dist/Knowledge Engine.app"
rm -rf "$app" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp "$target/kb-app" "$target/kb" "$target/kb-mcp" "$app/Contents/MacOS/"
cp third_party/pdfium/lib/libpdfium.dylib "$app/Contents/Frameworks/"
cp NOTICE "$app/Contents/Resources/NOTICE.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Knowledge Engine</string>
<key>CFBundleDisplayName</key><string>Knowledge Engine</string>
<key>CFBundleIdentifier</key><string>app.knowledge-engine</string>
<key>CFBundleExecutable</key><string>kb-app</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
PLIST
# 先签里面的，再签整个 .app
codesign --force -s - "$app/Contents/Frameworks/libpdfium.dylib"
for b in kb-app kb kb-mcp; do codesign --force -s - "$app/Contents/MacOS/$b"; done
codesign --force -s - "$app"
codesign --verify --deep --strict "$app"
(cd dist && ditto -c -k --keepParent "Knowledge Engine.app" "Knowledge-Engine-macos-arm64.zip")
echo "dist/Knowledge-Engine-macos-arm64.zip"
