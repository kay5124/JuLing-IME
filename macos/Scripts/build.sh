#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$scripts/../.." && pwd -P)
configuration=release
arch=$(uname -m)
identity=${JULING_SIGN_IDENTITY:-}
output="$root/dist/JuLing.app"
while (($#)); do
    case "$1" in
        --configuration) configuration=${2:?請指定組態} ;;
        --arch) arch=${2:?請指定架構} ;;
        --sign-identity) identity=${2:?請指定簽章身分} ;;
        --output) output=${2:?請指定輸出路徑} ;;
        *) echo "未知參數 $1" >&2; exit 2 ;;
    esac
    shift 2
done
case "$arch" in
    arm64|x86_64) architectures=("$arch") ;;
    universal) architectures=(arm64 x86_64) ;;
    *) echo '請指定 arm64、x86_64 或 universal' >&2; exit 2 ;;
esac
case "$configuration" in
    release) profile=release ;;
    debug) profile=dev ;;
    *) echo '請指定 release 或 debug' >&2; exit 2 ;;
esac
export JULING_ROOT="${JULING_ROOT:-$root}"
if [[ ! -f "$JULING_ROOT/vendor/McBopomofoWeb/src/McBopomofo/WebData.ts" ]]; then
    echo '缺少詞庫，請執行 git submodule update --init --recursive' >&2
    exit 1
fi
version=$(plutil -extract version raw "$root/package.json")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$output" == *.app ]] || exit 2
mkdir -p "$(dirname "$output")"
output="$(cd "$(dirname "$output")" && pwd -P)/$(basename "$output")"
work=$(mktemp -d "$(dirname "$output")/.juling-build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
app="$work/JuLing.app"
resources="$app/Contents/Resources"
bin="$app/Contents/MacOS"
mkdir -p "$bin" "$resources"
export MACOSX_DEPLOYMENT_TARGET=13.0
libraries=()
for cpu in "${architectures[@]}"; do
    target="${cpu/arm64/aarch64}-apple-darwin"
    cargo build --locked --manifest-path "$root/native/ffi/Cargo.toml" --profile "$profile" \
        --target "$target" --target-dir "$root/native/target"
    libraries+=("$root/native/target/$target/$configuration/libjuling_ffi.a")
done
export JULING_FFI_LIB_DIR="$work"
lipo -create "${libraries[@]}" -output "$work/libjuling_ffi.a"
binaries=()
settings_binaries=()
helpers=()
launchers=()
for cpu in "${architectures[@]}"; do
    args=(--package-path "$root/macos" --configuration "$configuration" --arch "$cpu")
    swift build "${args[@]}" --product JuLing
    path=$(swift build "${args[@]}" --show-bin-path)
    # Xcode 27 起兩種架構共用同一個輸出路徑，不先複製會被下一個架構覆蓋
    cp "$path/JuLing" "$work/JuLing-$cpu"
    lipo "$work/JuLing-$cpu" -verify_arch "$cpu"
    binaries+=("$work/JuLing-$cpu")
    swift build "${args[@]}" --product JuLingSettingsApp
    cp "$path/JuLingSettingsApp" "$work/settings-$cpu"
    lipo "$work/settings-$cpu" -verify_arch "$cpu"
    settings_binaries+=("$work/settings-$cpu")
    swiftc -target "$cpu-apple-macosx13.0" "$scripts/replace.swift" -o "$work/helper-$cpu"
    helpers+=("$work/helper-$cpu")
    swiftc -target "$cpu-apple-macosx13.0" "$scripts/launcher.swift" -o "$work/launcher-$cpu"
    launchers+=("$work/launcher-$cpu")
done
lipo -create "${binaries[@]}" -output "$bin/JuLing"
lipo -create "${helpers[@]}" -output "$bin/JuLingInstall"
swift "$scripts/generate-icons.swift" "$work"
iconutil -c icns "$work/AppIcon.iconset" -o "$resources/AppIcon.icns"
cp "$work"/menu-*.tiff "$root/native/engine/LICENSE-McBopomofo.txt" "$resources/"
cp -R "$root"/macos/Resources/*.lproj "$resources/"
plist="$app/Contents/Info.plist"
cp "$root/macos/Resources/Info.plist" "$plist"
settings_app="$app/Contents/Helpers/JuLingSettings.app"
mkdir -p "$settings_app/Contents/MacOS" "$settings_app/Contents/Resources"
lipo -create "${settings_binaries[@]}" -output "$settings_app/Contents/MacOS/JuLingSettings"
cp "$resources/AppIcon.icns" "$settings_app/Contents/Resources/"
cp -R "$root"/macos/Resources/*.lproj "$settings_app/Contents/Resources/"
cp "$root/macos/Resources/SettingsInfo.plist" "$settings_app/Contents/Info.plist"
for key in CFBundleShortVersionString CFBundleVersion; do
    plutil -replace "$key" -string "$version" "$plist"
    plutil -replace "$key" -string "$version" "$settings_app/Contents/Info.plist"
done
if [[ -z "$identity" ]]; then
    identity=$(security find-identity -v -p codesigning | awk '/"Apple Development:/ && !found {print $2; found=1}')
fi
if [[ -z "$identity" || "$identity" == ad-hoc ]]; then identity=-; fi
sign=(--force --sign "$identity")
if [[ "$identity" != - ]]; then sign+=(--options runtime --timestamp); fi
codesign "${sign[@]}" "$bin/JuLingInstall"
codesign "${sign[@]}" "$settings_app"
codesign "${sign[@]}" --deep "$app"
codesign --verify --deep --strict "$app"

# 建立可直接點開安裝與開啟設定的「句翎注音.app」（內嵌已簽章之 JuLing.app）
launcher_app="$work/句翎注音.app"
mkdir -p "$launcher_app/Contents/MacOS" "$launcher_app/Contents/Resources"
lipo -create "${launchers[@]}" -output "$launcher_app/Contents/MacOS/JuLingLauncher"
cp "$resources/AppIcon.icns" "$launcher_app/Contents/Resources/AppIcon.icns"
ditto "$app" "$launcher_app/Contents/Resources/JuLing.app"
cp "$root/macos/Resources/LauncherInfo.plist" "$launcher_app/Contents/Info.plist"
for key in CFBundleShortVersionString CFBundleVersion; do
    plutil -replace "$key" -string "$version" "$launcher_app/Contents/Info.plist"
done
codesign "${sign[@]}" "$launcher_app/Contents/MacOS/JuLingLauncher"
codesign "${sign[@]}" "$launcher_app"
codesign --verify --deep --strict "$launcher_app"

(cd "$work" && swift "$scripts/replace.swift" build "$output")
launcher_output="$(dirname "$output")/句翎注音.app"
rm -rf "$launcher_output"
ditto "$launcher_app" "$launcher_output"
echo "已建置句翎注音 ${version}（${arch}）於 $output 與 $launcher_output"
