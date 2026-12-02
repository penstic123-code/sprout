#!/bin/sh
# macOS 版的 fetch-pdfium.ps1：下 PDFium 预编译库到 third_party/pdfium/（git 不收）。
# 来源只认 bblanchon/pdfium-binaries 的 GitHub 发布页；版本和 Windows 版同一个 chromium/<BUILD>（third_party/pdfium/VERSION 里的 BUILD，
# 和根 Cargo.toml 里 pdfium-render 的 pdfium_<版本> 特性对上）。库文件落在 third_party/pdfium/lib/libpdfium.dylib。
set -eu
cd "$(dirname "$0")/.."
build=$(sed -n 's/.*pdfium_\([0-9][0-9]*\).*/\1/p' Cargo.toml | head -n 1)
tag="chromium/$build"
asset="pdfium-mac-arm64.tgz"
dir="third_party/pdfium"
if [ -f "$dir/lib/libpdfium.dylib" ] && [ "$(cat "$dir/VERSION.mac" 2>/dev/null)" = "$tag $asset" ]; then echo "pdfium $tag 已就绪"; exit 0; fi
rm -rf "$dir" && mkdir -p "$dir"
curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/download/$tag/$asset" -o "$dir/$asset"
tar -xzf "$dir/$asset" -C "$dir" && rm "$dir/$asset"
echo "$tag $asset" > "$dir/VERSION.mac"
echo "pdfium $tag 已下载"
