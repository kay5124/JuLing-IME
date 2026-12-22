#!/bin/bash
set -euo pipefail
dir="${JULING_INSTALL_DIR:-$HOME/Library/Input Methods}"
target="$dir/JuLing.app"
if [[ -e "$target" && ! -L "$target" && -x "$target/Contents/MacOS/JuLingInstall" ]]; then
    "$target/Contents/MacOS/JuLingInstall" uninstall "$target"
elif [[ -e "$target" ]]; then
    echo "無法安全移除 ${target}，請確認是否為句翎注音。" >&2
    exit 1
fi
if [[ -n "${JULING_APPLICATIONS_DIR:-}" ]]; then
    app_dirs=("$JULING_APPLICATIONS_DIR")
else
    app_dirs=("/Applications" "$HOME/Applications")
fi
for apps_dir in "${app_dirs[@]}"; do
    if [[ -n "$apps_dir" && -d "$apps_dir/句翎注音.app" && ! -L "$apps_dir/句翎注音.app" ]]; then
        rm -rf "$apps_dir/句翎注音.app"
    fi
done
echo "已解除安裝句翎注音。個人話術與設定已保留，如需清理請手動移除 $HOME/Library/Application Support/JuLingIME/"
