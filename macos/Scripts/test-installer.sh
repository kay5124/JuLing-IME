#!/bin/bash
# 用法：test-installer.sh [截圖輸出資料夾]
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d "${TMPDIR:-/tmp}/juling-installer-test.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
fail() { echo "$1" >&2; exit 1; }

xcrun --sdk macosx swiftc -swift-version 5 macos/Installer/Installer{Model,View}.swift \
    macos/Sources/JuLingSettings/{Theme,Controls,Notice}.swift macos/Tests/InstallerChecks/main.swift -o "$work/checks"
mkdir "$work/output"
"$work/checks" "$PWD/dist/句翎注音.app" "$work/output"
if [[ -n "${1:-}" ]]; then mkdir -p "$1"; cp "$work"/output/*.png "$1/"; fi

mkdir "$work/zip" "$work/served"
ditto -x -k dist/JuLing-IME-macOS-Installer.zip "$work/zip"
codesign --verify --deep --strict "$work/zip/安裝句翎注音.app"
[[ -f "$work/zip/打不開時請看這裡.txt" ]] || fail '安裝壓縮檔缺少說明。'

cp dist/JuLing-IME-macOS.dmg "$work/served/"
JULING_DOWNLOAD_BASE="file://$work/served" bash dist/install.sh --check
printf x >> "$work/served/JuLing-IME-macOS.dmg"
if JULING_DOWNLOAD_BASE="file://$work/served" bash dist/install.sh --check > "$work/tampered.log" 2>&1; then
    fail '安裝指令接受了被改過的檔案。'
fi
grep -q '下載的檔案不完整' "$work/tampered.log" || fail '安裝指令拒絕檔案的原因不符。'
echo '已驗證安裝程式畫面狀態、下載標記、壓縮檔與安裝指令。'
