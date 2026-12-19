$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$prior = $env:APPDATA
$env:JULING_WORKER = Join-Path $root 'native\target\x86_64-pc-windows-msvc\release\juling-engine.exe'
try {
    foreach ($target in 'x86_64-pc-windows-msvc', 'i686-pc-windows-msvc') {
        $sandbox = Join-Path ([IO.Path]::GetTempPath()) ("juling-upgrade-" + [guid]::NewGuid().ToString("N"))
        $env:JULING_SANDBOX = $sandbox
        $env:APPDATA = $sandbox
        & cargo test --locked --manifest-path "$root\native\Cargo.toml" -p juling_tip --target $target --lib upgrade_without_restarting_host -- --ignored --nocapture
        if ($LASTEXITCODE -ne 0) { throw "Worker handover failed on $target" }
    }
} finally {
    $env:APPDATA = $prior
    $env:JULING_SANDBOX = $null
    $env:JULING_WORKER = $null
}
