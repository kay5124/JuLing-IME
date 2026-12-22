#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=kay5124/JuLing-IME
asset=JuLing-IME-macOS.dmg
fail() { echo "$1" >&2; exit 1; }
api() { gh api "repos/$repo/$1"; }
sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }

[[ "$GITHUB_REPOSITORY" == "$repo" && "$GITHUB_REF" == refs/heads/master &&
   "$GITHUB_EVENT_NAME" == workflow_dispatch && "$GITHUB_SHA" == "$APPROVED_COMMIT" &&
   "$APPROVED_COMMIT" =~ ^[0-9a-f]{40}$ && "$CI_RUN" =~ ^[1-9][0-9]*$ &&
   "$APPROVED_HASH" =~ ^[0-9a-f]{64}$ && "$APPROVED_SIGNATURE" =~ ^[A-Za-z0-9+/]{86}==$ ]] ||
    fail '發版來源或核准參數不符。'
tag="v$(plutil -extract version raw package.json)"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail '無效版本。'
check_master() {
    [[ "$(api git/ref/heads/master | jq -er '.object.sha')" == "$APPROVED_COMMIT" ]] ||
        fail 'master 最新提交已變更。'
}
check_tag() {
    local ref
    ref=$(api "git/ref/tags/$tag" | jq -er --arg ref "refs/tags/$tag" 'select(.ref == $ref) | .object')
    if [[ "$(jq -er .type <<< "$ref")" == tag ]]; then
        ref=$(api "git/tags/$(jq -er .sha <<< "$ref")" | jq -er '.object')
    fi
    [[ "$(jq -er 'select(.type == "commit") | .sha' <<< "$ref")" == "$APPROVED_COMMIT" ]] ||
        fail '版本標籤未指向核准的提交。'
}
check_master
attempt=$(api "actions/runs/$CI_RUN" | jq -er --arg sha "$APPROVED_COMMIT" --arg repo "$repo" '
    select(.head_sha == $sha and .head_branch == "master" and .head_repository.full_name == $repo
        and .event == "push" and .path == ".github/workflows/macos.yml"
        and .status == "completed" and .conclusion == "success") | .run_attempt') ||
    fail '找不到此提交成功的 master macOS CI。'
[[ "$attempt" =~ ^[1-9][0-9]*$ ]] || fail '無效的 CI 執行次數。'
work=$(mktemp -d "$RUNNER_TEMP/juling-release.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
gh run download "$CI_RUN" --repo "$repo" --name "JuLing-macOS-$APPROVED_COMMIT-$attempt" --dir "$work"
shopt -s dotglob nullglob
files=("$work"/*)
file="$work/$asset"
[[ ${#files[@]} == 2 && -f "$file" && ! -L "$file" && -f "$file.sha256" && ! -L "$file.sha256" ]] ||
    fail 'CI 產物內容不符。'
[[ $(stat -f %z "$file") -le 67108864 && $(stat -f %z "$file.sha256") -le 128 ]] ||
    fail 'CI 產物大小超出限制。'
[[ "$(sha "$file")" == "$APPROVED_HASH" && "$(cat "$file.sha256")" == "$APPROVED_HASH  $asset" ]] ||
    fail 'DMG 雜湊不符。'
printf '%s' "$APPROVED_SIGNATURE" | /usr/bin/base64 -D > "$file.sig"
bash macos/Scripts/sign-release.sh --verify-only --dmg "$file"

tag_count=$(api "git/matching-refs/tags/$tag" | jq -er --arg ref "refs/tags/$tag" '[.[] | select(.ref == $ref)] | length')
check_master
if [[ "$tag_count" == 1 ]]; then
    check_tag
    gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease,tagName |
        jq -e --arg tag "$tag" '.tagName == $tag and .isDraft == false and .isPrerelease == false' ||
        fail '目標並非已發佈的正式版本。'
    gh release upload "$tag" "$file" "$file.sig" --repo "$repo" --clobber
elif [[ "$tag_count" == 0 ]]; then
    gh release create "$tag" "$file" "$file.sig" --draft --repo "$repo" --target "$APPROVED_COMMIT" \
        --title "JuLing IME $tag" --notes "macOS SHA-256: $APPROVED_HASH"
else
    fail '版本標籤數量異常。'
fi
verify_assets() {
    local release name hash
    release=$(gh release view "$tag" --repo "$repo" --json assets,isDraft,targetCommitish,tagName)
    if [[ "$1" == draft ]]; then
        jq -e --arg sha "$APPROVED_COMMIT" '.isDraft and .targetCommitish == $sha and (.assets | length == 2)' <<< "$release" ||
            fail '發版草稿內容異常。'
    else
        jq -e --arg tag "$tag" '.isDraft == false and .tagName == $tag' <<< "$release" || fail '發版狀態異常。'
    fi
    for name in "$asset" "$asset.sig"; do
        hash=$(sha "$work/$name")
        jq -e --arg name "$name" --arg digest "sha256:$hash" '
            [.assets[] | select(.name == $name)] |
            length == 1 and .[0].state == "uploaded" and .[0].digest == $digest' <<< "$release" ||
            fail "遠端檔案核對失敗 $name"
    done
}
if [[ "$tag_count" == 0 ]]; then
    verify_assets draft
    check_master
    api "git/matching-refs/tags/$tag" | jq -e --arg ref "refs/tags/$tag" 'all(.[]; .ref != $ref)' ||
        fail '建立草稿後版本標籤已被使用。'
    gh release edit "$tag" --repo "$repo" --draft=false --latest
fi
check_tag
verify_assets published
