#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
launcher="dist/句翎注音.app"
output=dist/JuLing-IME-macOS-Installer.zip
[[ -x "$launcher/Contents/MacOS/JuLingLauncher" ]] || {
    echo '請先執行 bash macos/Scripts/build.sh' >&2
    exit 1
}
version=$(plutil -extract CFBundleShortVersionString raw "$launcher/Contents/Info.plist")
identity=${JULING_SIGN_IDENTITY:--}
work=$(mktemp -d dist/.juling-installer.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
app="$work/stage/安裝句翎注音.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

binaries=()
pids=()
for cpu in $(lipo -archs "$launcher/Contents/MacOS/JuLingLauncher"); do
    xcrun --sdk macosx swiftc -O -swift-version 5 -target "$cpu-apple-macosx13.0" macos/Installer/*.swift \
        macos/Sources/JuLingSettings/{Theme,Controls,Notice}.swift -o "$work/installer-$cpu" &
    pids+=($!)
    binaries+=("$work/installer-$cpu")
done
for pid in "${pids[@]}"; do wait "$pid"; done
lipo -create "${binaries[@]}" -output "$app/Contents/MacOS/JuLingInstaller"
cp "$launcher/Contents/Resources/AppIcon.icns" "$app/Contents/Resources/"
ditto "$launcher" "$app/Contents/Resources/句翎注音.app"
plist="$app/Contents/Info.plist"
cp macos/Resources/LauncherInfo.plist "$plist"
plutil -replace CFBundleDisplayName -string '安裝句翎注音' "$plist"
plutil -replace CFBundleName -string '安裝句翎注音' "$plist"
plutil -replace CFBundleExecutable -string JuLingInstaller "$plist"
plutil -replace CFBundleIdentifier -string com.juling.inputmethod.JuLing.Installer "$plist"
for key in CFBundleShortVersionString CFBundleVersion; do plutil -replace "$key" -string "$version" "$plist"; done
sign=(--force --sign "$identity")
if [[ "$identity" != - ]]; then sign+=(--options runtime --timestamp); fi
codesign "${sign[@]}" "$app"
codesign --verify --deep --strict "$app"
cp macos/Installer/打不開時請看這裡.txt "$work/stage/"
ditto -c -k --norsrc "$work/stage" "$work/installer.zip"
mv -f "$work/installer.zip" "$output"
echo "已建立 $output"
