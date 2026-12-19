param([Parameter(Mandatory)][string]$Target)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$logo = [xml](Get-Content (Join-Path $PSScriptRoot '..\assets\icon.svg') -Raw -Encoding UTF8)
$orange = [Drawing.ColorTranslator]::FromHtml($logo.svg.rect.fill)
$glyph = $logo.svg.text.InnerText
if (!$glyph) { throw 'Missing JuLing logo' }

function Draw-WidthMark([Drawing.Graphics]$Graphics, [int]$Size, [string]$Letter) {
    # Draw at tray scale so the glyph is independent of fonts on the build machine.
    $pen = [Drawing.Pen]::new([Drawing.Color]::White, 1.5)
    try {
        $Graphics.ScaleTransform(($Size - 1) / 15.0, ($Size - 1) / 15.0)
        if ($Letter -eq [char]0x534A) {
            $Graphics.DrawLine($pen, 7.5, 2.0, 7.5, 13.0)
            $Graphics.DrawLine($pen, 3.5, 2.9, 5.2, 5.3)
            $Graphics.DrawLine($pen, 11.5, 2.9, 9.8, 5.3)
            $Graphics.DrawLine($pen, 3.0, 6.8, 12.0, 6.8)
            $Graphics.DrawLine($pen, 2.0, 9.9, 13.0, 9.9)
        } else {
            $Graphics.DrawLines($pen, [Drawing.PointF[]]@(
                [Drawing.PointF]::new(2.1, 6.2),
                [Drawing.PointF]::new(7.5, 2.1),
                [Drawing.PointF]::new(12.9, 6.2)
            ))
            $Graphics.DrawLine($pen, 4.2, 6.5, 10.8, 6.5)
            $Graphics.DrawLine($pen, 7.5, 6.5, 7.5, 12.5)
            $Graphics.DrawLine($pen, 3.9, 9.5, 11.1, 9.5)
            $Graphics.DrawLine($pen, 2.6, 12.5, 12.4, 12.5)
        }
    } finally {
        $pen.Dispose()
    }
}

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
        if ($Letter -eq [char]0x534A -or $Letter -eq [char]0x5168) {
            Draw-WidthMark $g $Size $Letter
        } else {
            $g.DrawString($Letter,$font,[Drawing.Brushes]::White,[Drawing.PointF]::new($Size/2, $Size*0.51),$format)
        }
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
Write-JuLingIcon 'JuLingHalf.ico' ([Drawing.ColorTranslator]::FromHtml('#1565B5')) ([char]0x534A)
Write-JuLingIcon 'JuLingFull.ico' ([Drawing.ColorTranslator]::FromHtml('#7844AD')) ([char]0x5168)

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
