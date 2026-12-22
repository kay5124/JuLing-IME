#!/bin/bash
# 用法：release.sh check | prepare | publish <Windows 安裝檔 SHA-256>
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
repo=kay5124/JuLing-IME
key=${JULING_RELEASE_KEY:-$HOME/.config/juling-ime/release-signing-key.pem}
dmg=JuLing-IME-macOS.dmg
exe=JuLing-IME-Setup.exe
mac_files=("$dmg" "$dmg.sha256" JuLing-IME-macOS-Installer.zip install.sh)
fail() { echo "$1" >&2; exit 1; }
sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/juling-release.XXXXXXXX")
trap 'rm -rf "$work"' EXIT

version=$(plutil -extract version raw package.json)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail '無效版本。'
tag="v$version"
notes="installer/notes/$tag.md"
commit=$(git rev-parse HEAD)

run_parallel() {
    local names=() pids=() name i failed=0
    for name in "$@"; do
        (set -euo pipefail; "$name") > "$work/$name.log" 2>&1 &
        names+=("$name")
        pids+=($!)
    done
    for i in "${!pids[@]}"; do
        if wait "${pids[$i]}"; then
            echo "通過 ${names[$i]}"
        else
            failed=1
            echo "失敗 ${names[$i]}" >&2
            tail -n 60 "$work/${names[$i]}.log" >&2
        fi
    done
    [[ $failed == 0 ]] || fail '本機檢查未通過，未發佈任何內容。'
}

check_rust() {
    export CARGO_TARGET_DIR="$root/native/target/release-check"
    cargo fmt --manifest-path native/Cargo.toml --all -- --check
    cargo clippy --locked --manifest-path native/engine/Cargo.toml --all-targets -- -D warnings
    cargo clippy --locked --manifest-path native/ffi/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --manifest-path native/engine/Cargo.toml
    cargo test --locked --manifest-path native/ffi/Cargo.toml
    swift macos/Scripts/test-signature.swift
}
check_swift() {
    local ffi="$root/native/target/release-check-ffi"
    cargo build --locked --manifest-path native/ffi/Cargo.toml --target-dir "$ffi"
    JULING_FFI_LIB_DIR="$ffi/debug" swift test --package-path macos \
        --scratch-path "$root/native/target/release-check-swift" --jobs 4
}
build_universal() {
    local file arch
    CARGO_INCREMENTAL=0 JULING_SIGN_IDENTITY=- bash macos/Scripts/build.sh --arch universal
    for file in dist/JuLing.app/Contents/MacOS/* dist/JuLing.app/Contents/Helpers/*.app/Contents/MacOS/* dist/句翎注音.app/Contents/MacOS/*; do
        for arch in arm64 x86_64; do lipo "$file" -verify_arch "$arch"; done
    done
}
test_install() { bash macos/Scripts/test-install.sh; }
package_dmg() {
    bash macos/Scripts/package-dmg.sh
    (cd dist && shasum -a 256 -c "$dmg.sha256")
    hdiutil verify "dist/$dmg"
}
package_installer() { JULING_SIGN_IDENTITY=- bash macos/Scripts/package-installer.sh; }
test_installer() { bash macos/Scripts/test-installer.sh; }

check_source() {
    [[ -z "$(git status --porcelain --untracked-files=normal)" ]] || fail '工作樹有未提交的改動。'
    [[ -s "$notes" ]] || fail "缺少更新說明 ${notes}。"
    [[ -f "$key" ]] || fail "找不到發版私鑰 ${key}。"
    [[ "$(gh api "repos/$repo/git/ref/heads/master" --jq .object.sha)" == "$commit" ]] ||
        fail '目前提交不是 master 最新提交，請先推上。'
    [[ "$(gh api "repos/$repo/git/matching-refs/tags/$tag" --jq "[.[] | select(.ref == \"refs/tags/$tag\")] | length")" == 0 ]] ||
        fail "$tag 已發佈，請先升版。"
}
check_key_continuity() {
    local previous
    previous=$(gh api "repos/$repo/releases/latest" --jq .tag_name)
    gh api "repos/$repo/contents/native/updater/public-key.hex?ref=$previous" \
        -H 'Accept: application/vnd.github.raw' > "$work/previous-key.hex"
    [[ "$(tr -d '[:space:]' < "$work/previous-key.hex")" == "$(tr -d '[:space:]' < native/updater/public-key.hex)" ]] ||
        fail "更新公鑰與 $previous 不同，現有使用者會驗簽失敗。換鑰版本須以舊私鑰手動簽章。"
}
check_all() {
    export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
    run_parallel check_rust check_swift build_universal
    run_parallel test_install package_dmg package_installer
    run_parallel test_installer
}
draft() { gh release view "$tag" --repo "$repo" --json assets,isDraft,targetCommitish; }
assert_asset() {
    jq -e --arg name "$(basename "$2")" --arg digest "sha256:$(sha "$2")" '
        [.assets[] | select(.name == $name)] |
        length == 1 and .[0].state == "uploaded" and .[0].digest == $digest' <<< "$1" > /dev/null ||
        fail "遠端檔案核對失敗 $(basename "$2")"
}

prepare() {
    check_source
    check_key_continuity
    check_all
    check_source
    gh release create "$tag" "${mac_files[@]/#/dist/}" --draft --repo "$repo" \
        --target "$commit" --title "JuLing IME $tag" --notes-file "$notes"
    echo "草稿已建立。請在 Windows 執行 installer/build-release.ps1 -Commit $commit"
}

publish() {
    local approved=$1 state file
    [[ "$approved" =~ ^[0-9a-f]{64}$ ]] || fail '請提供 Windows 安裝檔的 SHA-256。'
    check_source
    check_key_continuity
    state=$(draft)
    jq -e --arg sha "$commit" '.isDraft and .targetCommitish == $sha' <<< "$state" > /dev/null ||
        fail '找不到此提交的發版草稿。'
    cp "${mac_files[@]/#/dist/}" "$work/"
    gh release download "$tag" --repo "$repo" --pattern "$exe" --dir "$work"
    [[ "$(sha "$work/$exe")" == "$approved" ]] || fail 'Windows 安裝檔雜湊不符。'
    for file in "${mac_files[@]}" "$exe"; do assert_asset "$state" "$work/$file"; done
    for file in "$dmg" "$exe"; do
        bash macos/Scripts/sign-release.sh --key "$key" --file "$work/$file"
        bash macos/Scripts/sign-release.sh --verify-only --file "$work/$file"
    done
    { cat "$notes"; printf '\n\nWindows SHA-256: %s\nmacOS SHA-256: %s\n' "$approved" "$(sha "$work/$dmg")"; } > "$work/notes.md"
    gh release upload "$tag" "$work/$dmg.sig" "$work/$exe.sig" --repo "$repo" --clobber
    state=$(draft)
    jq -e --argjson count "$((${#mac_files[@]} + 3))" '.isDraft and (.assets | length == $count)' <<< "$state" > /dev/null ||
        fail '發版草稿內容異常。'
    for file in "${mac_files[@]}" "$dmg.sig" "$exe" "$exe.sig"; do assert_asset "$state" "$work/$file"; done
    check_source
    gh release edit "$tag" --repo "$repo" --notes-file "$work/notes.md" --draft=false --latest
    mkdir "$work/public"
    for file in "$dmg" "$exe"; do
        curl -fsSL --retry 5 --retry-all-errors -o "$work/public/$file" "https://github.com/$repo/releases/download/$tag/$file"
        curl -fsSL --retry 5 --retry-all-errors -o "$work/public/$file.sig" "https://github.com/$repo/releases/download/$tag/$file.sig"
        bash macos/Scripts/sign-release.sh --verify-only --file "$work/public/$file"
    done
    echo "已發佈並從公開網址驗簽通過 https://github.com/$repo/releases/tag/$tag"
}

case "${1:-}" in
    check) check_all ;;
    prepare) prepare ;;
    publish) publish "${2:-}" ;;
    *) fail '用法：release.sh check | prepare | publish <Windows 安裝檔 SHA-256>' ;;
esac
