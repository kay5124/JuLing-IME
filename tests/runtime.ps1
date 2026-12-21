param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$dumpbin = Get-Command dumpbin.exe -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty Source
if (!$dumpbin) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' |
        Sort-Object -Descending | Select-Object -First 1
}
if (!$dumpbin) { throw 'Cannot inspect installer dependencies without dumpbin.exe' }

$files = @(Get-ChildItem -LiteralPath $Directory -File | Where-Object Extension -In '.dll', '.exe')
if (!$files.Count) { throw "No installed binaries in $Directory" }
foreach ($file in $files) {
    $imports = & $dumpbin /nologo /dependents $file.FullName
    if ($LASTEXITCODE -ne 0 -or !($imports -match '^\s*kernel32\.dll\s*$')) {
        throw "Cannot read imports of $($file.Name)"
    }
    $external = $imports -match '^\s*(vcruntime|msvcp|concrt)\d+\w*\.dll\s*$'
    if ($external) { throw "$($file.Name) requires a separate Visual C++ runtime: $external" }
}
Write-Output "Checked $($files.Count) installed binaries for external Visual C++ dependencies."
