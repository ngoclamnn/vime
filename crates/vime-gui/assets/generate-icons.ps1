# Generates the Vime app icon, the embedded .ico and the tray bitmaps.
#
# Everything is drawn with System.Drawing so the assets stay reproducible and
# crisp at small sizes (each size is supersampled, not just downscaled from one
# large bitmap).
#
#   powershell -ExecutionPolicy Bypass -File generate-icons.ps1

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$outDir = Split-Path -Parent $MyInvocation.MyCommand.Path

function New-RoundedRectPath([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

# Draw one icon at the given size. `enabled` picks the VI (indigo) or EN (slate)
# palette. Rendering is supersampled 4x for smooth edges.
function New-Icon([int]$size, [bool]$enabled) {
    $scale = [Math]::Max($size * 4, 128)
    $bmp = New-Object System.Drawing.Bitmap($scale, $scale, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $top = if ($enabled) { [System.Drawing.Color]::FromArgb(255, 99, 102, 241) } else { [System.Drawing.Color]::FromArgb(255, 148, 163, 184) }
    $bottom = if ($enabled) { [System.Drawing.Color]::FromArgb(255, 37, 99, 235) } else { [System.Drawing.Color]::FromArgb(255, 100, 116, 139) }

    $rect = New-Object System.Drawing.Rectangle(0, 0, $scale, $scale)
    $shape = New-RoundedRectPath 0 0 $scale $scale ($scale * 0.22)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, $top, $bottom, 90)
    $g.FillPath($brush, $shape)

    # Subtle top sheen so the badge does not look flat-dead at large sizes.
    $sheenRect = New-Object System.Drawing.Rectangle(0, 0, $scale, [int]($scale * 0.55))
    $sheen = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $sheenRect,
        [System.Drawing.Color]::FromArgb(60, 255, 255, 255),
        [System.Drawing.Color]::FromArgb(0, 255, 255, 255),
        90)
    $g.SetClip($shape)
    $g.FillRectangle($sheen, $sheenRect)
    $g.ResetClip()

    # Tone mark (tilde) above the V: a Vietnamese signature, only when it can
    # actually be resolved.
    if ($size -ge 32) {
        $tilde = New-Object System.Drawing.Drawing2D.GraphicsPath
        $tilde.AddBezier(
            [single]($scale * 0.380), [single]($scale * 0.235),
            [single]($scale * 0.445), [single]($scale * 0.160),
            [single]($scale * 0.555), [single]($scale * 0.310),
            [single]($scale * 0.620), [single]($scale * 0.235))
        $tildeColor = if ($enabled) { [System.Drawing.Color]::FromArgb(255, 251, 191, 36) } else { [System.Drawing.Color]::FromArgb(255, 226, 232, 240) }
        $tildePen = New-Object System.Drawing.Pen($tildeColor, [single]($scale * 0.050))
        $tildePen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
        $tildePen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
        $g.DrawPath($tildePen, $tilde)
        $tildePen.Dispose(); $tilde.Dispose()
    }

    # Bold geometric V.
    $vPen = New-Object System.Drawing.Pen([System.Drawing.Color]::White, [single]($scale * 0.135))
    $vPen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $vPen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $vPen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $points = @(
        (New-Object System.Drawing.PointF([single]($scale * 0.300), [single]($scale * 0.330))),
        (New-Object System.Drawing.PointF([single]($scale * 0.500), [single]($scale * 0.700))),
        (New-Object System.Drawing.PointF([single]($scale * 0.700), [single]($scale * 0.330)))
    )
    $g.DrawLines($vPen, $points)

    $vPen.Dispose(); $brush.Dispose(); $shape.Dispose(); $sheen.Dispose(); $g.Dispose()

    if ($scale -eq $size) { return $bmp }

    $target = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $tg = [System.Drawing.Graphics]::FromImage($target)
    $tg.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
    $tg.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $tg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $tg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $tg.DrawImage($bmp, 0, 0, $size, $size)
    $tg.Dispose(); $bmp.Dispose()
    return $target
}

function Get-PngBytes([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bytes = $ms.ToArray()
    $ms.Dispose()
    return $bytes
}

# Classic 32-bit DIB entry. GDI+ (and older Windows code paths) cannot decode
# PNG-compressed icons, so small sizes are stored this way.
function Get-DibBytes([System.Drawing.Bitmap]$bmp) {
    $w = $bmp.Width
    $h = $bmp.Height
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)

    $bw.Write([UInt32]40)              # biSize
    $bw.Write([Int32]$w)               # biWidth
    $bw.Write([Int32]($h * 2))         # biHeight (XOR + AND)
    $bw.Write([UInt16]1)               # biPlanes
    $bw.Write([UInt16]32)              # biBitCount
    $bw.Write([UInt32]0)               # BI_RGB
    $bw.Write([UInt32]($w * $h * 4))   # biSizeImage
    $bw.Write([Int32]0); $bw.Write([Int32]0)
    $bw.Write([UInt32]0); $bw.Write([UInt32]0)

    for ($y = $h - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $w; $x++) {
            $c = $bmp.GetPixel($x, $y)
            $bw.Write([byte]$c.B); $bw.Write([byte]$c.G)
            $bw.Write([byte]$c.R); $bw.Write([byte]$c.A)
        }
    }

    $maskStride = [Math]::Floor(($w + 31) / 32) * 4
    $mask = New-Object byte[] ($maskStride * $h)
    $bw.Write([byte[]]$mask)

    $bytes = $ms.ToArray()
    $bw.Close()
    return $bytes
}

function Write-Ico([string]$path, $items) {
    $fs = [System.IO.File]::Create($path)
    $bw = New-Object System.IO.BinaryWriter($fs)
    $bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$items.Count)
    $offset = 6 + 16 * $items.Count
    foreach ($it in $items) {
        $dim = if ($it.Size -ge 256) { 0 } else { $it.Size }
        $bw.Write([byte]$dim); $bw.Write([byte]$dim)
        $bw.Write([byte]0); $bw.Write([byte]0)
        $bw.Write([UInt16]1); $bw.Write([UInt16]32)
        $bw.Write([UInt32]$it.Bytes.Length); $bw.Write([UInt32]$offset)
        $offset += $it.Bytes.Length
    }
    foreach ($it in $items) { $bw.Write([byte[]]$it.Bytes) }
    $bw.Flush(); $bw.Close()
}

function Save-Rgba([System.Drawing.Bitmap]$bmp, [string]$path) {
    $rect = New-Object System.Drawing.Rectangle(0, 0, $bmp.Width, $bmp.Height)
    $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $bytes = New-Object byte[] ($data.Stride * $bmp.Height)
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
    $bmp.UnlockBits($data)

    $rgba = New-Object byte[] ($bmp.Width * $bmp.Height * 4)
    for ($y = 0; $y -lt $bmp.Height; $y++) {
        for ($x = 0; $x -lt $bmp.Width; $x++) {
            $i = $y * $data.Stride + $x * 4
            $j = ($y * $bmp.Width + $x) * 4
            $rgba[$j] = $bytes[$i + 2]
            $rgba[$j + 1] = $bytes[$i + 1]
            $rgba[$j + 2] = $bytes[$i]
            $rgba[$j + 3] = $bytes[$i + 3]
        }
    }
    [System.IO.File]::WriteAllBytes($path, $rgba)
}

$icoSizes = 16, 20, 24, 32, 48, 64, 128, 256
$items = @()
foreach ($s in $icoSizes) {
    $bmp = New-Icon $s $true
    $payload = Get-DibBytes $bmp
    $items += @{ Size = $s; Bytes = $payload }
    if ($s -eq 256) { $bmp.Save((Join-Path $outDir 'vime-icon.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
}
Write-Ico (Join-Path $outDir 'vime.ico') $items

$tray = New-Icon 32 $true
Save-Rgba $tray (Join-Path $outDir 'tray-vi.rgba')
$tray.Dispose()

$trayOff = New-Icon 32 $false
Save-Rgba $trayOff (Join-Path $outDir 'tray-en.rgba')
$trayOff.Dispose()

"icons written to $outDir"
Get-ChildItem $outDir -File | Select-Object Name, Length
