#!/bin/bash
set -euo pipefail
dir="${JULING_INSTALL_DIR:-$HOME/Library/Input Methods}"
if [[ -d "$dir" ]]; then
    dir=$(cd "$dir" && pwd -P)
    app="$dir/JuLing.app"
    if [[ -e "$app" || -L "$app" ]]; then
        [[ ! -L "$app" ]] || { echo '拒絕移除符號連結。' >&2; exit 1; }
        codesign --verify --deep --strict -R='identifier "com.juling.inputmethod.JuLing"' "$app"
        "$app/Contents/MacOS/JuLingInstall" uninstall "$app"
    fi
fi
echo "已解除安裝句翎注音。個人話術與設定已保留，如需清理請手動移除 $HOME/Library/Application Support/JuLingIME/"
