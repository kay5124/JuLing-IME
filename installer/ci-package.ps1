Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$repository = 'kay5124/JuLing-IME'

function Assert-JuLingSignature([string]$tag, [string]$digest, [byte[]]$signature) {
    $hex = (Get-Content "$PSScriptRoot\..\native\updater\public-key.hex" -Raw).Trim()
    if ($hex -cnotmatch '^04[0-9a-f]{128}$' -or $signature.Length -ne 64) { throw 'Invalid signing material' }
    $blob = [byte[]](0x45,0x43,0x53,0x31,32,0,0,0)
    for ($i=2; $i -lt $hex.Length; $i+=2) { $blob += [Convert]::ToByte($hex.Substring($i,2),16) }
    $key = [Security.Cryptography.CngKey]::Import($blob,[Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    try {
        $verifier = [Security.Cryptography.ECDsaCng]::new($key)
        try {
            $verifier.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
            $message = [Text.Encoding]::ASCII.GetBytes("$tag JuLing-IME-Setup.exe $digest")
            if (!$verifier.VerifyData($message,$signature)) { throw 'Update signature rejected' }
        } finally { $verifier.Dispose() }
    } finally { $key.Dispose() }
}

function Get-JuLingApi([string]$Endpoint) {
    $body = & gh api "repos/$repository/$Endpoint"
    if ($LASTEXITCODE) { throw "Cannot read $Endpoint" }
    ($body -join [Environment]::NewLine) | ConvertFrom-Json
}

function Assert-JuLingTarget([string]$Sha, [string]$Tag) {
    if ((Get-JuLingApi 'git/ref/heads/master').object.sha -cne $Sha) {
        throw 'The approved commit is not the master tip'
    }
    foreach ($existing in (Get-JuLingApi "git/matching-refs/tags/$Tag")) {
        if ($existing.ref -ceq "refs/tags/$Tag") { throw 'Version tag already exists' }
    }
}

function Get-JuLingPackage([long]$RunId, [string]$Sha) {
    if ($Sha -cnotmatch '^[0-9a-f]{40}$' -or $RunId -le 0) { throw 'Invalid release request' }
    $run = Get-JuLingApi "actions/runs/$RunId"
    if ($run.head_sha -cne $Sha -or $run.head_branch -cne 'master' -or
        $run.head_repository.full_name -cne $repository -or $run.event -cne 'push' -or
        $run.path -cne '.github/workflows/windows.yml' -or $run.status -cne 'completed' -or
        $run.conclusion -cne 'success') { throw 'Expected successful master Windows CI for this commit' }
    $version = (Get-Content "$PSScriptRoot\..\package.json" -Raw -Encoding UTF8 | ConvertFrom-Json).version
    if ($version -cnotmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version' }
    $tag = "v$version"
    Assert-JuLingTarget $Sha $tag
    $name = "JuLing-Windows-$Sha-$($run.run_attempt)"
    $dir = Join-Path ([IO.Path]::GetTempPath()) ("JuLing-release-" + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($dir)
    & gh run download "$RunId" --repo $repository --name $name --dir $dir | Out-Host
    if ($LASTEXITCODE) { throw 'CI artifact download failed' }
    $file = Join-Path $dir 'JuLing-IME-Setup.exe'
    $item = Get-Item -LiteralPath $file
    if ($item.PSIsContainer -or $item.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        @(Get-ChildItem -Force -LiteralPath $dir).Count -ne 1 -or $item.Length -gt 32MB -or
        $item.VersionInfo.FileVersion.Trim() -cne "$version.0" -or $item.VersionInfo.ProductName.Trim() -cne ([string][char]0x53E5 + [char]0x7FCE + [char]0x6CE8 + [char]0x97F3)) {
        throw 'Unexpected artifact contents or installer version'
    }
    [pscustomobject]@{
        File = $file
        Directory = $dir
        Tag = $tag
        Hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}
