param(
    [Parameter(Mandatory, ParameterSetName='Install')][string]$Compiler,
    [Parameter(Mandatory, ParameterSetName='Install')][string]$Version,
    [Parameter(Mandatory, ParameterSetName='Contracts')][switch]$ContractsOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'native\target'
$iss = Join-Path $root 'installer\JuLing.iss'
$scriptText = Get-Content $iss -Raw -Encoding UTF8
foreach ($required in @(
    'AppId={{27D60287-4E75-4B2E-BF22-CF804C5BD477}', 'UsePreviousAppDir=yes',
    '#define ClassId "{{19FDAA14-4076-4630-B428-FFE91A041AC3}"',
    'CLSID\{{42ECA834-94C9-4FFE-801B-1A8CB4046C6C}\InprocServer32',
    'CLSID\{{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}\InprocServer32',
    'CloseApplications=no', 'RestartApplications=no',
    'ValueData: "{code:BinaryDir}\JuLing64-{#Ver}.dll"',
    'ValueData: "{code:BinaryDir}\JuLing32-{#Ver}.dll"',
    'ValueData: """{code:BinaryDir}\JuLingUpdate-{#Ver}.exe"""',
    'juling-tray.exe"; DestDir: "{code:BinaryDir}"; DestName: "JuLingTray-{#Ver}.exe"',
    'Source: "..\native\target\JuLingProfile.ico"; DestDir: "{code:BinaryDir}"',
    'Source: "..\native\target\JuLingHalf.ico"; DestDir: "{code:BinaryDir}"',
    'Source: "..\native\target\JuLingFull.ico"; DestDir: "{code:BinaryDir}"',
    'Root: HKLM64; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JuLingTray"; ValueData: """{code:BinaryDir}\JuLingTray-{#Ver}.exe"""; Flags: uninsdeletevalue',
    'Filename: "{code:BinaryDir}\JuLingTray-{#Ver}.exe"; Parameters: "--exit"; RunOnceId: "JuLingExitTray"; Flags: runhidden waituntilterminated',
    "ExecAsOriginalUser(BinaryDir('') + '\JuLingTray-{#Ver}.exe', '--replace',",
    "BinaryDir(''), SW_HIDE, ewNoWait, ResultCode)",
    'if (CurStep <> ssPostInstall) or WizardSilent then Exit;',
    'Filename: "{code:BinaryDir}\JuLingEditor-{#Ver}.exe"',
    'Parameters: "--settings"; IconFilename: "{code:BinaryDir}\JuLing.ico"',
    'AppUserModelID: "JuLing.IME.Settings"', 'AppUserModelID: "JuLing.IME.Library"',
    'UninstallDisplayName=', 'UninstallDisplayIcon={code:BinaryDir}\JuLing.ico',
    "ExecAsOriginalUser(BinaryDir('') + '\juling-enable.exe', '--enable',",
    'Parameters: "--remove"; RunOnceId: "JuLingRemoveKeyboard"'
)) {
    if (!$scriptText.Contains($required)) { throw "Missing installer contract: $required" }
}
foreach ($generation in 'Legacy', 'Previous') {
    foreach ($bits in '32', '64') {
        $entry = 'Root: HKLM' + $bits + '; Subkey: "{#' + $generation + 'Path}"; ValueType: string; ValueData: "{code:BinaryDir}\JuLing' + $bits + '-{#Ver}.dll"; Check: Has' + $generation + $bits
        $guard = "RegValueExists(HKLM$bits, ExpandConstant('{#${generation}Path}'), '')"
        if (!$scriptText.Contains($entry) -or !$scriptText.Contains($guard)) {
            throw "Invalid $generation alias for $bits-bit COM"
        }
    }
}
$registration = Get-Content "$root\native\src\registration.rs" -Raw -Encoding UTF8
if (!$registration.Contains('installed_path("JuLingProfile.ico")')) { throw 'Wrong TSF profile icon' }
$fileOnly = $scriptText -replace '(?ms)^#ifndef FileTest\r?\n.*?^#endif\b', ''
if ($fileOnly -match 'ExecAsOriginalUser|\[UninstallRun\]|\[Registry\]') {
    throw 'FileTest must not launch helpers or register startup tasks'
}
if ($scriptText.IndexOf('or WizardSilent then Exit;') -gt $scriptText.IndexOf('ExecAsOriginalUser(')) {
    throw 'Silent install must skip personal activation'
}
if ($ContractsOnly) {
    Write-Output 'COM aliases, tray handoff and isolated FileTest contracts passed.'
    return
}
Add-Type -AssemblyName System.Drawing
foreach ($name in 'JuLingHalf.ico', 'JuLingFull.ico') {
    $raw = [IO.File]::ReadAllBytes((Join-Path $target $name))
    $sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
    if ([BitConverter]::ToUInt16($raw, 4) -ne $sizes.Count) { throw "Missing sizes: $name" }
    $offset = 6
    foreach ($size in $sizes) {
        $start = [BitConverter]::ToInt32($raw, $offset + 12)
        $length = [BitConverter]::ToInt32($raw, $offset + 8)
        $stream = [IO.MemoryStream]::new($raw, $start, $length)
        try {
            $image = [Drawing.Image]::FromStream($stream)
            try {
                if ($image.Width -ne $size -or $image.Height -ne $size) { throw "Invalid $size px icon: $name" }
            } finally { $image.Dispose() }
        } finally { $stream.Dispose() }
        $offset += 16
    }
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
        if ($slot -eq 1) { & "$PSScriptRoot\runtime.ps1" -Directory $dir }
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
                          "JuLingEngine-$Version.exe", "JuLingUpdate-$Version.exe", "JuLingTray-$Version.exe",
                          'juling-enable.exe', 'JuLing.ico', 'JuLingProfile.ico', 'JuLingHalf.ico', 'JuLingFull.ico',
                          'traC.ico', 'simC.ico', 'eng.ico') {
            Lock-InstalledFile (Join-Path $dir $file)
        }
        $profileIcon = Get-FileHash "$dir\JuLingProfile.ico"
        $hashes = foreach ($name in 'JuLing.ico', 'JuLingHalf.ico', 'JuLingFull.ico') {
            $hash = (Get-FileHash "$dir\$name").Hash
            if ($hash -ne (Get-FileHash "$target\$name").Hash) { throw "Stale tray icon: $name" }
            $hash
        }
        if (($hashes | Sort-Object -Unique).Count -ne 3) { throw 'Duplicate tray icons' }
        if ($profileIcon.Hash -ne (Get-FileHash "$target\JuLingProfile.ico").Hash -or
            $profileIcon.Hash -eq (Get-FileHash "$dir\JuLing.ico").Hash) { throw 'Invalid TSF profile icon' }
        foreach ($tool in 'Engine', 'Tray') {
            $expectedTool = Get-FileHash "$target\x86_64-pc-windows-msvc\release\juling-$tool.exe"
            $actualTool = Get-FileHash "$dir\JuLing$tool-$Version.exe"
            if ($actualTool.Hash -ne $expectedTool.Hash) { throw "Invalid $tool payload" }
        }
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
