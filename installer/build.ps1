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
function Invoke-WheatCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args returned $LASTEXITCODE" }
}
Invoke-WheatCargo test --locked --manifest-path native/Cargo.toml --workspace
foreach ($target in 'x86_64-pc-windows-msvc', 'i686-pc-windows-msvc') {
    Invoke-WheatCargo build --locked --manifest-path native/Cargo.toml --target $target --release --lib --example probe
    $env:WHEAT_TEST_DIR = Join-Path ([IO.Path]::GetTempPath()) ("wheat-probe-" + [guid]::NewGuid().ToString("N"))
    & "$root\native\target\$target\release\examples\probe.exe"
    if ($LASTEXITCODE -ne 0) { throw "COM probe failed for $target" }
}
& $compiler /Q "$PSScriptRoot\Wheat.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed' }
$setup = Join-Path $root 'dist\Wheat-IME-Setup.exe'
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup)
if ($info.FileVersion.Trim() -ne '0.2.0.0') { throw "Unexpected installer version $($info.FileVersion)" }
Get-FileHash -LiteralPath $setup -Algorithm SHA256 | Format-List
