#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
app="$scripts/../../dist/JuLing.app"
if [[ "$0" == *.command ]]; then app="$scripts/JuLing.app"; fi
while (($#)); do
    case "$1" in
        --app) app=${2:?請指定 JuLing.app 路徑}; shift 2 ;;
        --build) bash "$scripts/build.sh"; shift ;;
        *) echo "未知參數 $1" >&2; exit 2 ;;
    esac
done
if [[ ! -d "$app" || -L "$app" ]]; then
    echo '找不到 JuLing.app，請先執行 bash macos/Scripts/build.sh 或使用 install.sh --build。' >&2
    exit 1
fi
dir="${JULING_INSTALL_DIR:-$HOME/Library/Input Methods}"
mkdir -p "$dir"
dir=$(cd "$dir" && pwd -P)
work=$(mktemp -d "$dir/.juling-install.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
staged="$work/JuLing.app"
ditto "$app" "$staged"
codesign --verify --deep --strict -R='identifier "com.juling.inputmethod.JuLing"' "$staged"
"$staged/Contents/MacOS/JuLingInstall" install "$dir/JuLing.app"
echo "句翎注音輸入法已安裝至 $dir/JuLing.app"

launcher_src="$(dirname "$app")/句翎注音.app"
if [[ -d "$launcher_src" && ! -L "$launcher_src" ]]; then
    if [[ -n "${JULING_APPLICATIONS_DIR:-}" ]]; then
        apps_dir="$JULING_APPLICATIONS_DIR"
    elif [[ -w /Applications ]]; then
        apps_dir="/Applications"
    else
        apps_dir="$HOME/Applications"
    fi
    mkdir -p "$apps_dir"
    rm -rf "$apps_dir/句翎注音.app"
    ditto "$launcher_src" "$apps_dir/句翎注音.app"
    echo "句翎注音設定 App 已安裝至 $apps_dir/句翎注音.app"
fi

echo '已註冊並嘗試啟用「句翎注音」。若右上角輸入法清單尚未出現，請到「系統設定 → 鍵盤 → 文字輸入 → 編輯」按「＋」加入「句翎注音」，或重新開啟輸入程式。'
