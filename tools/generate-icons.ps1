<#
.SYNOPSIS
    Generates TinyTube app icons (PNG + multi-size ICO) in all accent colours
    using built-in Windows .NET System.Drawing (zero external dependencies).
#>
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.Drawing

$RepoRoot = Split-Path -Parent $PSScriptRoot
$AssetsDir = Join-Path $RepoRoot "assets"
$AccentDir = Join-Path $AssetsDir "accent"
New-Item -ItemType Directory -Force -Path $AccentDir | Out-Null

$Accents = @(0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000)
$DefaultPlay = 0xFF0000
$CanvasSize = 1024

function New-Color {
    param([int]$Hex, [int]$Alpha = 255)
    return [System.Drawing.Color]::FromArgb($Alpha, (($Hex -shr 16) -band 255), (($Hex -shr 8) -band 255), ($Hex -band 255))
}

function Add-RoundedRectPath {
    param(
        [System.Drawing.Drawing2D.GraphicsPath]$Path,
        [float]$X, [float]$Y, [float]$W, [float]$H, [float]$R
    )
    $d = $R * 2.0
    $Path.AddArc($X, $Y, $d, $d, 180, 90)
    $Path.AddArc($X + $W - $d, $Y, $d, $d, 270, 90)
    $Path.AddArc($X + $W - $d, $Y + $H - $d, $d, $d, 0, 90)
    $Path.AddArc($X, $Y + $H - $d, $d, $d, 90, 90)
    $Path.CloseFigure()
}

function Add-QuadBezier {
    param(
        [System.Drawing.Drawing2D.GraphicsPath]$Path,
        [float]$X0, [float]$Y0, [float]$CX, [float]$CY, [float]$X2, [float]$Y2
    )
    # Exact conversion from quadratic Bezier (P0, C, P2) to cubic Bezier (P0, C1, C2, P2)
    $c1x = $X0 + (2.0 / 3.0) * ($CX - $X0)
    $c1y = $Y0 + (2.0 / 3.0) * ($CY - $Y0)
    $c2x = $X2 + (2.0 / 3.0) * ($CX - $X2)
    $c2y = $Y2 + (2.0 / 3.0) * ($CY - $Y2)
    $Path.AddBezier($X0, $Y0, $c1x, $c1y, $c2x, $c2y, $X2, $Y2)
}

function New-TinyTubeBitmap {
    param(
        [int]$PlayHex,
        [bool]$DarkBg = $true
    )

    $bmp = New-Object System.Drawing.Bitmap($CanvasSize, $CanvasSize, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)

        $k = [float]($CanvasSize / 64.0)

        # Squircle background (#18181B dark or #FFFFFF light) with subtle crisp rim
        $bgColor = if ($DarkBg) { New-Color 0x18181B } else { New-Color 0xFFFFFF }
        $rimColor = if ($DarkBg) { New-Color 0x303036 } else { New-Color 0xE4E4E7 }
        $tColor = if ($DarkBg) { New-Color 0xFFFFFF } else { New-Color 0x18181B }
        $playColor = New-Color $PlayHex

        $squircle = New-Object System.Drawing.Drawing2D.GraphicsPath
        Add-RoundedRectPath -Path $squircle -X (2.0 * $k) -Y (2.0 * $k) -W (60.0 * $k) -H (60.0 * $k) -R (16.0 * $k)

        $bgBrush = New-Object System.Drawing.SolidBrush($bgColor)
        $rimPen = New-Object System.Drawing.Pen($rimColor, [float](1.2 * $k))
        $g.FillPath($bgBrush, $squircle)
        $g.DrawPath($rimPen, $squircle)
        $bgBrush.Dispose()
        $rimPen.Dispose()
        $squircle.Dispose()

        # Transform glyph coordinates (64x64 viewBox) into squircle with ~19% safe-area padding
        $glyphScale = [float](0.78 * $k)
        $offsetX = [float]((32.0 - 32.0 * 0.78 + 0.6) * $k)
        $offsetY = [float]((32.0 - 32.0 * 0.78) * $k)
        $g.TranslateTransform($offsetX, $offsetY)
        $g.ScaleTransform($glyphScale, $glyphScale)

        # 1. Bold geometric lowercase 't' (exact match to assets/logo.svg)
        $tPath = New-Object System.Drawing.Drawing2D.GraphicsPath
        # Top-left corner
        $tPath.AddArc(15.5, 8.0, 5.0, 5.0, 180, 90)
        # Top-right corner
        $tPath.AddArc(20.0, 8.0, 5.0, 5.0, 270, 90)
        $tPath.AddLine(25.0, 10.5, 25.0, 17.5)
        # Crossbar top-right & bottom-right
        $tPath.AddArc(27.0, 17.5, 5.0, 5.0, 270, 90)
        $tPath.AddArc(27.0, 20.5, 5.0, 5.0, 0, 90)
        $tPath.AddLine(29.5, 25.5, 25.0, 25.5)
        $tPath.AddLine(25.0, 25.5, 25.0, 42.0)
        # Inner foot arc: center (29.5,42), r=4.5, from 180 deg sweep -90 deg -> (29.5, 46.5)
        $tPath.AddArc(25.0, 37.5, 9.0, 9.0, 180, -90)
        # Extend 0.5px under Play triangle for a 100% seamless join
        $tPath.AddLine(29.5, 46.5, 34.0, 46.5)
        $tPath.AddLine(34.0, 46.5, 34.0, 56.0)
        $tPath.AddLine(34.0, 56.0, 29.5, 56.0)
        # Outer foot arc: center (29.5,42), r=14.0, from 90 deg sweep +90 deg -> (15.5, 42)
        $tPath.AddArc(15.5, 28.0, 28.0, 28.0, 90, 90)
        $tPath.AddLine(15.5, 42.0, 15.5, 25.5)
        # Crossbar bottom-left & top-left
        $tPath.AddArc(8.5, 20.5, 5.0, 5.0, 90, 90)
        $tPath.AddArc(8.5, 17.5, 5.0, 5.0, 180, 90)
        $tPath.AddLine(11.0, 17.5, 15.5, 17.5)
        $tPath.CloseFigure()

        $tBrush = New-Object System.Drawing.SolidBrush($tColor)
        $g.FillPath($tBrush, $tPath)
        $tBrush.Dispose()
        $tPath.Dispose()

        # 2. Rounded Play triangle flush against x=33.5, baseline y=56
        $pPath = New-Object System.Drawing.Drawing2D.GraphicsPath
        Add-QuadBezier -Path $pPath -X0 33.5 -Y0 30.5 -CX 33.5 -CY 26.8 -X2 36.66 -Y2 28.72
        $pPath.AddLine(36.66, 28.72, 54.15, 39.38)
        Add-QuadBezier -Path $pPath -X0 54.15 -Y0 39.38 -CX 57.5 -CY 41.4 -X2 54.15 -Y2 43.42
        $pPath.AddLine(54.15, 43.42, 33.5, 56.0)
        $pPath.CloseFigure()

        $pBrush = New-Object System.Drawing.SolidBrush($playColor)
        $g.FillPath($pBrush, $pPath)
        $pBrush.Dispose()
        $pPath.Dispose()
    }
    finally {
        $g.Dispose()
    }
    return $bmp
}

function Resize-Bitmap {
    param([System.Drawing.Bitmap]$Src, [int]$Size)
    $dst = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($dst)
    try {
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
        $g.DrawImage($Src, 0, 0, $Size, $Size)
    }
    finally {
        $g.Dispose()
    }
    return $dst
}

function Save-Png {
    param([System.Drawing.Bitmap]$Src, [int]$Size, [string]$OutPath)
    $resized = Resize-Bitmap -Src $Src -Size $Size
    try {
        $resized.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    finally {
        $resized.Dispose()
    }
}

function Save-MultiSizeIco {
    param([System.Drawing.Bitmap]$Src, [string]$OutPath)
    $sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
    $pngBlobs = @()
    foreach ($sz in $sizes) {
        $resized = Resize-Bitmap -Src $Src -Size $sz
        $ms = New-Object System.IO.MemoryStream
        try {
            $resized.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
            $pngBlobs += ,($ms.ToArray())
        }
        finally {
            $ms.Dispose()
            $resized.Dispose()
        }
    }

    $fs = [System.IO.File]::Create($OutPath)
    $bw = New-Object System.IO.BinaryWriter($fs)
    try {
        # ICONDIR header
        $bw.Write([UInt16]0)
        $bw.Write([UInt16]1)
        $bw.Write([UInt16]$sizes.Count)

        $offset = [UInt32](6 + 16 * $sizes.Count)
        for ($i = 0; $i -lt $sizes.Count; $i++) {
            $sz = $sizes[$i]
            $blob = $pngBlobs[$i]
            $dim = if ($sz -ge 256) { [byte]0 } else { [byte]$sz }
            $bw.Write($dim)          # bWidth
            $bw.Write($dim)          # bHeight
            $bw.Write([byte]0)       # bColorCount
            $bw.Write([byte]0)       # bReserved
            $bw.Write([UInt16]1)     # wPlanes
            $bw.Write([UInt16]32)    # wBitCount
            $bw.Write([UInt32]$blob.Length)
            $bw.Write($offset)
            $offset += [UInt32]$blob.Length
        }
        foreach ($blob in $pngBlobs) {
            $bw.Write($blob)
        }
    }
    finally {
        $bw.Dispose()
        $fs.Dispose()
    }
}

$defaultBmp = New-TinyTubeBitmap -PlayHex $DefaultPlay -DarkBg $true
try {
    Save-Png -Src $defaultBmp -Size 256 -OutPath (Join-Path $AssetsDir "logo.png")
    Save-MultiSizeIco -Src $defaultBmp -OutPath (Join-Path $AssetsDir "tinytube.ico")
    Write-Output "wrote assets/logo.png & assets/tinytube.ico"
}
finally {
    $defaultBmp.Dispose()
}

foreach ($a in $Accents) {
    $playCol = if ($a -eq 0xFF0033) { $DefaultPlay } else { $a }
    $hex = "{0:x6}" -f $a
    $bmp = New-TinyTubeBitmap -PlayHex $playCol -DarkBg $true
    try {
        Save-Png -Src $bmp -Size 256 -OutPath (Join-Path $AccentDir "$hex.png")
        Save-MultiSizeIco -Src $bmp -OutPath (Join-Path $AccentDir "$hex.ico")
        Write-Output "wrote assets/accent/$hex.{png,ico}"
    }
    finally {
        $bmp.Dispose()
    }
}
