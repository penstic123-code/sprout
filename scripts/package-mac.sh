#!/bin/sh
# macOS 打包：release 编译三个程序，收进 dist/Sprout.app（假设已 cargo build --release、已 fetch-pdfium-mac.sh），
# 用 ad-hoc 签名（不用付费开发者账号；别的 Mac 上第一次要右键 → 打开），再用 hdiutil 打成拖进"应用程序"的 .dmg（.app + 指向 /Applications 的链接，不需要额外工具）。
# 程序旁边放 kb-mcp 和 kb（kb-ai 找 kb-mcp 就是 exe 旁边）；PDFium 放 Contents/Frameworks（kb-app books.rs 会找那里）；
# 主题等 assets 已经编进程序，不再放磁盘上一份。
set -eu
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}/release"
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
app="dist/Sprout.app"
dmg="dist/Sprout-$version-macos-arm64.dmg"
rm -rf "$app" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp "$target/kb-app" "$target/kb" "$target/kb-mcp" "$app/Contents/MacOS/"
cp third_party/pdfium/lib/libpdfium.dylib "$app/Contents/Frameworks/"
# 第三方声明：仓库里的 NOTICE 后面接上 pdfium-binaries 和 PDFium 各组件的许可证原文（同 package.ps1）
notice="$app/Contents/Resources/NOTICE.txt"
cp NOTICE "$notice"
for f in third_party/pdfium/LICENSE third_party/pdfium/licenses/*; do
    [ -f "$f" ] || continue
    printf '

==== libpdfium: %s ====

' "$(basename "$f")" >> "$notice"
    cat "$f" >> "$notice"
done
cp assets/icon/sprout.icns "$app/Contents/Resources/sprout.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Sprout</string>
<key>CFBundleDisplayName</key><string>Sprout</string>
<key>CFBundleIdentifier</key><string>app.sprout.desktop</string>
<key>CFBundleIconFile</key><string>sprout</string>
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
# .dmg：卷里放 .app 和 /Applications 的链接，用户拖过去就装好。UDZO = 压缩只读。
stage=$(mktemp -d)
cp -R "$app" "$stage/"
# 试用说明只在 docs/tester-guide.md 写一份
cp docs/tester-guide.md "$stage/使用说明.txt"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
hdiutil create -volname "Sprout" -srcfolder "$stage" -ov -format UDZO "$dmg"
rm -rf "$stage"
echo "$dmg"
