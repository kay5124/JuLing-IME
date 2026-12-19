param([switch]$Initialize, [string]$PackageDirectory)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$name = 'JuLing-IME-Release-v1'
if ($Initialize) {
    if ([Security.Cryptography.CngKey]::Exists($name)) { throw 'Key already exists' }
    $key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, $name)
} else {
    $key = [Security.Cryptography.CngKey]::Open($name)
}
try {
    # CNG ECCPUBLICBLOB: magic, cbKey, x, y. SEC1 uncompressed starts with 04.
    $blob = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    $public = '04' + [BitConverter]::ToString($blob[8..71]).Replace('-', '').ToLowerInvariant()
    if ($Initialize) { Write-Output $public; return }
    $root = Split-Path -Parent $PSScriptRoot
    if ($public -cne (Get-Content "$root\native\updater\public-key.hex" -Raw).Trim()) {
        throw 'Unexpected signing key'
    }
    $asset = 'JuLing-IME-Setup.exe'
    if (!$PackageDirectory) { $PackageDirectory = Join-Path $root 'dist' }
    $file = Join-Path $PackageDirectory $asset
    $version = (Get-Content "$root\package.json" -Encoding UTF8 -Raw | ConvertFrom-Json).version
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($file)
    if ($info.FileVersion.Trim() -ne "$version.0") { throw 'Installer version mismatch' }
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $message = [Text.Encoding]::ASCII.GetBytes("v$version $asset $hash")
    $signer = [Security.Cryptography.ECDsaCng]::new($key)
    try {
        $signer.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
        $signature = $signer.SignData($message)
        if (!$signer.VerifyData($message, $signature)) { throw 'Invalid signature' }
        [IO.File]::WriteAllBytes("$file.sig", $signature)
        $updater = Join-Path $root 'native\target\x86_64-pc-windows-msvc\release\juling-update.exe'
        $check = Start-Process -FilePath $updater -ArgumentList '--verify-local', ('"' + $file + '"') -WindowStyle Hidden -Wait -PassThru
        if ($check.ExitCode -ne 0) { throw 'Updater did not accept this version and signature' }
    } finally { $signer.Dispose() }
} finally { $key.Dispose() }
