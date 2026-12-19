. "$PSScriptRoot\ci-package.ps1"
if ($env:GITHUB_REF -cne 'refs/heads/master' -or $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
    $env:GITHUB_REPOSITORY -cne $repository -or $env:GITHUB_SHA -cne $env:APPROVED_COMMIT) {
    throw 'Only the approved master workflow can publish'
}
$package = Get-JuLingPackage $env:CI_RUN $env:GITHUB_SHA
if ($package.Hash -cne $env:APPROVED_HASH) { throw 'Installer has changed since approval' }
$signature = [Convert]::FromBase64String($env:APPROVED_SIGNATURE)
$file = $package.File
$tag = $package.Tag
Assert-JuLingSignature $tag $package.Hash $signature

[IO.File]::WriteAllBytes("$file.sig", $signature)
$notesPath = Join-Path $PSScriptRoot "notes\$tag.md"
$notes = Get-Content -LiteralPath $notesPath -Encoding UTF8 -Raw
$notes += [Environment]::NewLine + [Environment]::NewLine + "SHA-256: " + $package.Hash
Assert-JuLingTarget $env:GITHUB_SHA $tag
& gh release create $tag $file "$file.sig" --draft --repo $repository --target $env:GITHUB_SHA --title "JuLing IME $tag" --notes $notes
if ($LASTEXITCODE) { throw 'Unable to stage release' }
$draft = & gh release view $tag --repo $repository --json assets,isDraft,targetCommitish | ConvertFrom-Json
if ($LASTEXITCODE -or !$draft.isDraft -or $draft.targetCommitish -cne $env:GITHUB_SHA -or
    $draft.assets.Count -ne 2) { throw 'Unexpected draft release' }
foreach ($asset in @($file, "$file.sig")) {
    $leaf = Split-Path $asset -Leaf
    $remote = @($draft.assets | Where-Object { $_.name -ceq $leaf })
    if ($remote.Count -ne 1 -or $remote[0].digest -ne "sha256:$((Get-FileHash $asset).Hash)") {
        throw 'Uploaded file digest mismatch'
    }
}
Assert-JuLingTarget $env:GITHUB_SHA $tag
& gh release edit $tag --repo $repository --draft=false --latest
if ($LASTEXITCODE) { throw 'Release not published' }
