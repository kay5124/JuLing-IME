param([Parameter(Mandatory)][long]$RunId)
. "$PSScriptRoot\ci-package.ps1"
$root = Split-Path -Parent $PSScriptRoot
$sha = git -C $root rev-parse HEAD
if ($LASTEXITCODE -or (git -C $root status --porcelain --untracked-files=normal)) {
    throw 'Use the clean checkout of the approved commit'
}
$package = Get-JuLingPackage $RunId $sha
& "$PSScriptRoot\sign-update.ps1" -PackageDirectory $package.Directory
$signature = [Convert]::ToBase64String([IO.File]::ReadAllBytes("$($package.File).sig"))
Write-Output "Approved $($package.Tag) $sha SHA256 $($package.Hash)"
Assert-JuLingTarget $sha $package.Tag
& gh workflow run release.yml --repo $repository --ref master -f "ci_run=$RunId" -f "commit=$sha" -f "digest=$($package.Hash)" -f "signature=$signature"
if ($LASTEXITCODE) { throw 'Release dispatch failed' }
