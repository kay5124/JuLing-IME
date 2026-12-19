$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$compiler = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (!$compiler) { throw 'Inno Setup 6 not found' }
function Invoke-JuLingCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args returned $LASTEXITCODE" }
}
Invoke-JuLingCargo test --locked --manifest-path native/Cargo.toml --workspace
Invoke-JuLingCargo build --locked --manifest-path native/Cargo.toml --target x86_64-pc-windows-msvc --release -p juling-update -p juling-editor
Invoke-JuLingCargo build --locked --manifest-path native/Cargo.toml --target x86_64-pc-windows-msvc --release --bin juling-enable
foreach ($target in 'x86_64-pc-windows-msvc', 'i686-pc-windows-msvc') {
    Invoke-JuLingCargo build --locked --manifest-path native/Cargo.toml --target $target --release --lib --example probe
    $env:JULING_TEST_DIR = Join-Path ([IO.Path]::GetTempPath()) ("juling-probe-" + [guid]::NewGuid().ToString("N"))
    & "$root\native\target\$target\release\examples\probe.exe"
    if ($LASTEXITCODE -ne 0) { throw "COM probe failed for $target" }
}
& $compiler /Q "$PSScriptRoot\JuLing.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed' }
$setup = Join-Path $root 'dist\JuLing-IME-Setup.exe'
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup)
$version = (Get-Content "$root\package.json" -Encoding UTF8 -Raw | ConvertFrom-Json).version
$packages = (& cargo metadata --no-deps --locked --format-version 1 --manifest-path native/Cargo.toml | ConvertFrom-Json).packages
if ($LASTEXITCODE -ne 0 -or @($packages | Where-Object { $_.version -ne $version }).Count) {
    throw 'Native component version mismatch'
}
if ($info.FileVersion.Trim() -ne "$version.0") { throw "Unexpected installer version $($info.FileVersion)" }
$manifest = Get-Content -LiteralPath "$root\native\src\profile.rs" -Encoding UTF8 -Raw
if ($manifest -notmatch 'const DISPLAY_NAME: &str = "([^"]+)"' -or $info.ProductName.Trim() -ne $Matches[1]) {
    throw "Unexpected installer name $($info.ProductName)"
}
& "$root\tests\installer-repair.ps1" -Compiler $compiler -Version $version
Get-FileHash -LiteralPath $setup -Algorithm SHA256 | Format-List
