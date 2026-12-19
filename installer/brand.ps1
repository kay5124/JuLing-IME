param([Parameter(Mandatory)][string]$Target)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$logo = [xml](Get-Content (Join-Path $PSScriptRoot '..\assets\icon.svg') -Raw -Encoding UTF8)
$orange = [Drawing.ColorTranslator]::FromHtml($logo.svg.rect.fill)
$glyph = $logo.svg.text.InnerText
if (!$glyph) { throw 'Missing JuLing logo' }

function New-JuLingIcon([int]$Size, [Drawing.Color]$Color = $orange, [string]$Letter = $glyph) {
    $bitmap = [Drawing.Bitmap]::new($Size, $Size)
    $g = [Drawing.Graphics]::FromImage($bitmap)
    $shape = [Drawing.Drawing2D.GraphicsPath]::new()
    $brush = [Drawing.SolidBrush]::new($Color)
    $format = [Drawing.StringFormat]::new()
    $format.Alignment = $format.LineAlignment = [Drawing.StringAlignment]::Center
    $font = [Drawing.Font]::new('Microsoft JhengHei UI', $Size * 0.68, [Drawing.FontStyle]::Bold, [Drawing.GraphicsUnit]::Pixel)
    try {
        $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
        $d = [int]($Size * 0.44)
        $end = $Size - $d - 1
        $shape.AddArc(0,0,$d,$d,180,90)
        $shape.AddArc($end,0,$d,$d,270,90)
        $shape.AddArc($end,$end,$d,$d,0,90)
        $shape.AddArc(0,$end,$d,$d,90,90)
        $shape.CloseFigure()
        $g.FillPath($brush,$shape)
        $g.DrawString($Letter,$font,[Drawing.Brushes]::White,[Drawing.PointF]::new($Size/2, $Size*0.51),$format)
    } finally {
        $font.Dispose(); $format.Dispose(); $brush.Dispose(); $shape.Dispose(); $g.Dispose()
    }
    return $bitmap
}

function Write-JuLingIcon([string]$Name, [Drawing.Color]$Color, [string]$Letter) {
    $sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
    $writer = [IO.BinaryWriter]::new([IO.File]::Create((Join-Path $Target $Name)))
    $images = [IO.MemoryStream]::new()
    try {
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]$sizes.Count)
        foreach ($size in $sizes) {
            $image = New-JuLingIcon $size $Color $Letter
            $stream = [IO.MemoryStream]::new()
            try {
                $image.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
                if ($Name -eq 'JuLing.ico' -and $size -eq 128) { $image.Save((Join-Path $Target 'header.png'), [Drawing.Imaging.ImageFormat]::Png) }
                $writer.Write([byte]($size % 256))
                $writer.Write([byte]($size % 256))
                $writer.Write([uint16]0)
                $writer.Write([uint16]1)
                $writer.Write([uint16]32)
                $writer.Write([uint32]$stream.Length)
                $writer.Write([uint32](6 + 16*$sizes.Count + $images.Length))
                $stream.WriteTo($images)
            } finally {
                $stream.Dispose(); $image.Dispose()
            }
        }
        $writer.Write($images.ToArray())
    } finally {
        $images.Dispose(); $writer.Dispose()
    }
}

Write-JuLingIcon 'JuLing.ico' $orange $glyph
Write-JuLingIcon 'JuLingProfile.ico' ([Drawing.ColorTranslator]::FromHtml('#626973')) ([char]0x6CE8)

$panel = [Drawing.Bitmap]::new(328,628)
$g = [Drawing.Graphics]::FromImage($panel)
$icon = New-JuLingIcon 156
$pen = [Drawing.Pen]::new([Drawing.Color]::FromArgb(66,255,255,255),2)
try {
    $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([Drawing.ColorTranslator]::FromHtml('#20252D'))
    foreach ($radius in 190,230,270,310,350,390) {
        $g.DrawEllipse($pen,-80-$radius,800-$radius,$radius*2,$radius*2)
    }
    $g.DrawImageUnscaled($icon,86,172)
    $panel.Save((Join-Path $Target 'welcome.png'), [Drawing.Imaging.ImageFormat]::Png)
} finally {
    $pen.Dispose(); $icon.Dispose(); $g.Dispose(); $panel.Dispose()
}
