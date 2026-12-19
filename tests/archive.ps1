$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead((Join-Path $PSScriptRoot '..\JuLing-Windows.zip'))
try {
    foreach ($name in 'JuLing/index.js', 'JuLing/JuLingEditor.exe', 'JuLing/readings.json', 'JuLing/ime.json', 'JuLing/icon.ico', 'JuLing/icons/simC.ico', 'JuLing/icons/traC.ico', 'README.txt') {
        $entry = $archive.GetEntry($name)
        if (!$entry -or !$entry.Length) { throw "Missing ZIP entry $name" }
        $stream = $entry.Open()
        try {
            $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
            $source = (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot "../dist/$name") -Algorithm SHA256).Hash
            if ($source -ne $hash) { throw "ZIP mismatch $name" }
        } finally { $stream.Dispose() }
    }
    Write-Output 'ZIP OK'
} finally { $archive.Dispose() }
