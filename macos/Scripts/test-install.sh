#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
app=${1:-"$scripts/../../dist/JuLing.app"}
work=$(mktemp -d /tmp/juling-install-test.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
export JULING_INSTALL_DIR="$work/Input Methods"
export JULING_APPLICATIONS_DIR="$work/Applications"
export JULING_SKIP_REGISTER=1
target="$JULING_INSTALL_DIR/JuLing.app"
bash "$scripts/install.sh" --app "$app"
codesign --verify --deep --strict "$target"
if [[ -d "$(dirname "$app")/句翎注音.app" ]]; then
    codesign --verify --deep --strict "$JULING_APPLICATIONS_DIR/句翎注音.app"
fi
printf 'import Foundation\nThread.sleep(forTimeInterval: 15)\n' | swiftc - -o "$work/JuLing"
cp "$work/JuLing" "$target/Contents/MacOS/JuLing"
"$target/Contents/MacOS/JuLing" & old=$!
"$work/JuLing" & other=$!
sleep 0.3
kill -0 "$old" "$other"
bash "$scripts/install.sh" --app "$app"
if kill -0 "$old" 2>/dev/null; then
    echo '舊版句翎未結束。' >&2
    exit 1
fi
kill -0 "$other"
kill "$other"
codesign --verify --deep --strict "$target"
bash "$scripts/uninstall.sh"
test ! -e "$target"
grep -q 'NSApplication\.shared' "$scripts/replace.swift" || {
    echo 'replace.swift 呼叫 TISRegisterInputSource 前缺少 NSApplication.shared 初始化。' >&2
    exit 1
}
echo '已驗證安裝、精確停止舊行程、保留同名程式、原地更新及卸載。'
