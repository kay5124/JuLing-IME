#!/bin/bash
# 句翎注音 macOS 安裝指令；加上 --check 只下載並核對，不安裝。
set -euo pipefail

main() {
    local tag=@TAG@ digest=@SHA256@ asset=JuLing-IME-macOS.dmg app
    fail() { echo "$1" >&2; exit 1; }
    [[ "$(uname -s)" == Darwin ]] || fail '這個指令只能在 Mac 使用。'
    [[ "$(sw_vers -productVersion | cut -d . -f 1)" -ge 13 ]] || fail '句翎注音需要 macOS 13 以上。'
    [[ $EUID != 0 ]] || fail '請用一般帳號執行，不要加 sudo。'
    work=$(mktemp -d "${TMPDIR:-/tmp}/juling-web-install.XXXXXXXX")
    mounted=
    cleanup() {
        if [[ -n "$mounted" ]]; then hdiutil detach -quiet -force "$work/volume" || true; fi
        rm -rf "$work"
    }
    trap cleanup EXIT

    echo "正在下載句翎注音 ${tag}…"
    curl -fL --progress-bar --retry 3 -o "$work/$asset" \
        "${JULING_DOWNLOAD_BASE:-https://github.com/kay5124/JuLing-IME/releases/download/$tag}/$asset"
    [[ "$(shasum -a 256 "$work/$asset" | cut -d ' ' -f 1)" == "$digest" ]] || fail '下載的檔案不完整，請重新執行。'
    mkdir "$work/volume"
    hdiutil attach -quiet -nobrowse -readonly -noautoopen -mountpoint "$work/volume" "$work/$asset"
    mounted=1
    app="$work/句翎注音.app"
    ditto "$work/volume/句翎注音.app" "$app"
    codesign --verify --deep --strict -R='identifier "com.juling.inputmethod.JuLing.Launcher"' "$app" ||
        fail '安裝檔案不完整，請重新執行。'
    if [[ "${1:-}" == --check ]]; then
        echo '下載與核對通過，未安裝。'
        return
    fi
    echo '正在安裝…'
    "$app/Contents/MacOS/JuLingLauncher" || fail '沒有安裝完成，請再試一次。'
    echo '已安裝。從右上角的輸入法選單選「句翎注音」就能開始打字。'
}

main "$@"
