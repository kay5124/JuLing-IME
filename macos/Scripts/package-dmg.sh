#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$scripts/../.." && pwd -P)
app="$root/dist/JuLing.app"
output="$root/dist/JuLing-IME-macOS.dmg"
while (($#)); do
    case "$1" in
        --app) app=${2:?請指定 JuLing.app 路徑} ;;
        --output) output=${2:?請指定 DMG 路徑} ;;
        *) echo "未知參數 $1" >&2; exit 2 ;;
    esac
    shift 2
done
[[ "$output" == *.dmg && -x "$app/Contents/MacOS/JuLingInstall" ]] || {
    echo '請指定 .dmg 輸出並先執行 bash macos/Scripts/build.sh' >&2
    exit 1
}
launcher_app="$(dirname "$app")/句翎注音.app"
mkdir -p "$(dirname "$output")"
work=$(mktemp -d "$(dirname "$output")/.juling-dmg.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
stage="$work/volume"
mkdir "$stage"
if [[ -d "$launcher_app" && ! -L "$launcher_app" ]]; then
    ditto "$launcher_app" "$stage/句翎注音.app"
    codesign --verify --deep --strict "$stage/句翎注音.app"
else
    ditto "$app" "$stage/JuLing.app"
    codesign --verify --deep --strict -R='identifier "com.juling.inputmethod.JuLing"' "$stage/JuLing.app"
    install -m 755 "$scripts/install.sh" "$stage/安裝句翎注音.command"
fi
cp "$root/macos/Resources/安裝說明.txt" "$stage/"
image="$work/JuLing.dmg"
hdiutil create -srcfolder "$stage" -volname '句翎注音' -fs HFS+ -format UDZO "$image"
identity=${JULING_SIGN_IDENTITY:-}
if [[ -n "$identity" && "$identity" != - && "$identity" != ad-hoc ]]; then
    codesign --force --timestamp --sign "$identity" "$image"
    codesign --verify --strict "$image"
fi
if [[ -n "${JULING_NOTARY_PROFILE:-}" ]]; then
    xcrun notarytool submit "$image" --keychain-profile "$JULING_NOTARY_PROFILE" --wait
    xcrun stapler staple "$image"
    xcrun stapler validate "$image"
fi
mv -f "$image" "$output"
(cd "$(dirname "$output")" && shasum -a 256 "$(basename "$output")") | tee "$output.sha256"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
sed -e "s/@TAG@/v$version/" -e "s/@SHA256@/$(cut -d ' ' -f 1 "$output.sha256")/" \
    "$root/macos/Installer/web-install.sh" > "$(dirname "$output")/install.sh"
