param([Parameter(Mandatory)][string]$Compiler, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'native\target'
$iss = Join-Path $root 'installer\JuLing.iss'
$scriptText = Get-Content $iss -Raw -Encoding UTF8
foreach ($required in @(
    'AppId={{27D60287-4E75-4B2E-BF22-CF804C5BD477}', 'UsePreviousAppDir=yes',
    '#define ClassId "{{42ECA834-94C9-4FFE-801B-1A8CB4046C6C}"',
    'CLSID\{{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}\InprocServer32',
    'JuLing64-{#Ver}.dll"; Check: HasLegacy64', 'JuLing32-{#Ver}.dll"; Check: HasLegacy32',
    'CloseApplications=no', 'RestartApplications=no',
    'ValueData: "{code:BinaryDir}\JuLing64-{#Ver}.dll"',
    'ValueData: "{code:BinaryDir}\JuLing32-{#Ver}.dll"',
    'ValueData: """{code:BinaryDir}\JuLingUpdate-{#Ver}.exe"""',
    'Filename: "{code:BinaryDir}\JuLingEditor-{#Ver}.exe"',
    'Parameters: "--settings"; IconFilename: "{code:BinaryDir}\JuLing.ico"',
    'AppUserModelID: "JuLing.IME.Settings"', 'AppUserModelID: "JuLing.IME.Library"',
    'UninstallDisplayName=', 'UninstallDisplayIcon={code:BinaryDir}\JuLing.ico',
    'ExecAsOriginalUser(', "'--enable'", 'Parameters: "--remove"; RunOnceId: "JuLingRemoveKeyboard"'
)) {
    if (!$scriptText.Contains($required)) { throw "Missing installer contract: $required" }
}
& $Compiler /Q /DFileTest $iss
if ($LASTEXITCODE -ne 0) { throw 'File-only installer compilation failed' }
$setup = Join-Path $target 'JuLing-FileTest.exe'
$sandbox = Join-Path $target ("repair-" + [guid]::NewGuid().ToString('N'))
$locks = [Collections.Generic.List[IO.FileStream]]::new()
function Invoke-FileInstall {
    $argsList = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', ('/DIR="' + $sandbox + '"'))
    $result = Start-Process -FilePath $setup -ArgumentList $argsList -WindowStyle Hidden -Wait -PassThru
    if ($result.ExitCode -ne 0) { throw "File-only install failed: $($result.ExitCode)" }
}
function Lock-InstalledFile([string]$Path) {
    $locks.Add([IO.File]::Open($Path, 'Open', 'Read', 'Read'))
}
try {
    [void][IO.Directory]::CreateDirectory($sandbox)
    foreach ($file in 'Wheat64-0.2.0.dll', 'JuLing64-0.4.0.dll', "JuLing64-$Version.dll") {
        $legacy = Join-Path $sandbox $file
        [IO.File]::Copy("$target\x86_64-pc-windows-msvc\release\juling_tip.dll", $legacy)
        Lock-InstalledFile $legacy
    }
    foreach ($slot in 1, 2) {
        Invoke-FileInstall
        $dir = Join-Path $sandbox "versions\$Version-$slot"
        $shell = New-Object -ComObject WScript.Shell
        $files = @(Get-ChildItem -LiteralPath "$sandbox\menu" -Filter '*.lnk' -File -Force)
        if ($files.Count -ne 3) { throw "Expected three shortcuts, got $($files.Count) at install $slot" }
        $links = foreach ($file in $files) {
            if (!$scriptText.Contains(('{#MenuDir}\' + $file.BaseName + '"'))) {
                throw "Unexpected shortcut name: $($file.Name)"
            }
            $probe = Join-Path $sandbox ("inspect-" + [guid]::NewGuid().ToString('N') + ".lnk")
            [IO.File]::Copy($file.FullName, $probe)
            $shell.CreateShortcut($probe)
        }
        if (@($links | Where-Object { $_.Arguments -eq '--settings' }).Count -ne 1 -or
            @($links | Where-Object { $_.Arguments -eq '--repair' }).Count -ne 1 -or
            @($links | Where-Object { !$_.Arguments }).Count -ne 1) {
            throw "Unexpected shortcut arguments at install $slot [$($links.Arguments -join ',')]"
        }
        foreach ($link in $links) {
            $targetName = if ($link.Arguments -eq '--repair') { 'juling-enable.exe' } else { "JuLingEditor-$Version.exe" }
            if ($link.TargetPath -ne "$dir\$targetName" -or
                $link.IconLocation.Split(',')[0] -ne "$dir\JuLing.ico") { throw 'Stale shortcut target or icon' }
        }
        foreach ($file in "JuLing64-$Version.dll", "JuLing32-$Version.dll", "JuLingEditor-$Version.exe",
                          "JuLingEngine-$Version.exe", "JuLingUpdate-$Version.exe", 'juling-enable.exe', 'JuLing.ico', 'traC.ico', 'simC.ico', 'eng.ico') {
            Lock-InstalledFile (Join-Path $dir $file)
        }
        $expectedWorker = Get-FileHash "$target\x86_64-pc-windows-msvc\release\juling-engine.exe"
        $actualWorker = Get-FileHash "$dir\JuLingEngine-$Version.exe"
        if ($actualWorker.Hash -ne $expectedWorker.Hash) { throw 'Invalid engine payload' }
        foreach ($arch in 'x86_64', 'i686') {
            $bits = if ($arch -eq 'x86_64') { '64' } else { '32' }
            $expected = Get-FileHash "$target\$arch-pc-windows-msvc\release\juling_tip.dll"
            $actual = Get-FileHash "$dir\JuLing$bits-$Version.dll"
            if ($actual.Hash -ne $expected.Hash) { throw "Invalid $bits-bit payload" }
        }
    }
    foreach ($lock in $locks) { $lock.Dispose() }
    $locks.Clear()
    $result = Start-Process -FilePath "$sandbox\unins000.exe" -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -WindowStyle Hidden -Wait -PassThru
    if ($result.ExitCode -ne 0 -or (Test-Path -LiteralPath "$sandbox\versions")) { throw 'Uninstall left installed versions' }
    if (Test-Path "$sandbox\menu\*.lnk") { throw 'Uninstall left shortcuts' }
    if (!(Test-Path -LiteralPath "$sandbox\Wheat64-0.2.0.dll")) { throw 'Uninstall removed an unmanaged file' }
    Write-Output 'Locked upgrade, same-version reinstall and uninstall passed.'
} finally {
    foreach ($lock in $locks) { $lock.Dispose() }
    if (Test-Path -LiteralPath $sandbox) {
        $resolved = (Resolve-Path -LiteralPath $sandbox).Path
        if ((Split-Path $resolved -Parent) -ne (Resolve-Path $target).Path -or
            (Split-Path $resolved -Leaf) -notmatch '^repair-[a-f0-9]{32}$') { throw 'Unexpected sandbox' }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
