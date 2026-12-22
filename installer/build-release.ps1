param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Commit,
    [switch]$SkipUpload
)
. "$PSScriptRoot\ci-package.ps1"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$started = Get-Date
$head = git rev-parse HEAD
if ($LASTEXITCODE -or $head -cne $Commit -or (git status --porcelain --untracked-files=normal)) {
    throw 'Use a clean checkout of the approved commit'
}
$version = (Get-Content "$root\package.json" -Raw -Encoding UTF8 | ConvertFrom-Json).version
if ($version -cnotmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version' }
$tag = "v$version"
if (!$SkipUpload) { Assert-JuLingTarget $Commit $tag }
$bash = "$env:ProgramFiles\Git\bin\bash.exe"
if (!(Test-Path -LiteralPath $bash)) { throw 'Git Bash not found' }

git submodule update --init --recursive
if ($LASTEXITCODE) { throw 'Submodule update failed' }
$npm = Start-Process npm.cmd -ArgumentList 'ci','--prefix','vendor/McBopomofoWeb','--ignore-scripts','--no-audit','--no-fund' -NoNewWindow -PassThru
$null = $npm.Handle
& cargo fmt --manifest-path native/Cargo.toml --all -- --check
$format = $LASTEXITCODE
& cargo clippy --locked --manifest-path native/Cargo.toml --workspace --all-targets -- -D warnings
$lint = $LASTEXITCODE
$npm.WaitForExit()
if ($format -or $lint -or $npm.ExitCode) { throw "Checks failed: fmt=$format clippy=$lint npm=$($npm.ExitCode)" }
& $bash .claude/land-check
if ($LASTEXITCODE) { throw 'land-check failed' }

$file = Join-Path $root 'dist\JuLing-IME-Setup.exe'
$item = Get-Item -LiteralPath $file
if ($item.LastWriteTime -lt $started -or $item.Length -gt 32MB -or $item.VersionInfo.FileVersion.Trim() -cne "$version.0") {
    throw 'Unexpected installer output'
}
$hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
if (!$SkipUpload) {
    Assert-JuLingTarget $Commit $tag
    $draft = & gh release view $tag --repo $repository --json isDraft,targetCommitish | ConvertFrom-Json
    if ($LASTEXITCODE -or !$draft.isDraft -or $draft.targetCommitish -cne $Commit) { throw 'Expected a draft release for this commit' }
    & gh release upload $tag $file --repo $repository --clobber
    if ($LASTEXITCODE) { throw 'Upload failed' }
}
Write-Output "windows-sha256=$hash"
Write-Output "elapsed-seconds=$([int]((Get-Date) - $started).TotalSeconds)"
