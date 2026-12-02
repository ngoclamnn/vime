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

# Draw one icon at the given size. `style` picks the palette:
# 'app' is the flat indigo V badge used for the app icon and the VI tray state,
# 'app-off' is the same badge in slate gray for the EN tray state.
# Rendering is supersampled 4x for smooth edges.
function New-Icon([int]$size, [string]$style) {
    $scale = [Math]::Max($size * 4, 128)
    $bmp = New-Object System.Drawing.Bitmap($scale, $scale, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $bg = if ($style -eq 'app-off') { [System.Drawing.Color]::FromArgb(255, 148, 163, 184) }
          else { [System.Drawing.Color]::FromArgb(255, 79, 70, 229) }

    # Flat badge, no gradient or sheen: the cleanest read at tray sizes.
    $shape = New-RoundedRectPath 0 0 $scale $scale ($scale * 0.27)
    $brush = New-Object System.Drawing.SolidBrush($bg)
    $g.FillPath($brush, $shape)

    # Bold geometric letter filling most of the badge: always a V.
    $vPen = New-Object System.Drawing.Pen([System.Drawing.Color]::White, [single]($scale * 0.155))
    $vPen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $vPen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $vPen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $points = @(
        (New-Object System.Drawing.PointF([single]($scale * 0.280), [single]($scale * 0.310))),
        (New-Object System.Drawing.PointF([single]($scale * 0.500), [single]($scale * 0.720))),
        (New-Object System.Drawing.PointF([single]($scale * 0.720), [single]($scale * 0.310)))
    )
    $g.DrawLines($vPen, $points)
    $vPen.Dispose()

    $brush.Dispose(); $shape.Dispose(); $g.Dispose()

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
    $bmp = New-Icon $s 'app'
    $payload = Get-DibBytes $bmp
    $items += @{ Size = $s; Bytes = $payload }
    if ($s -eq 256) { $bmp.Save((Join-Path $outDir 'vime-icon.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
}
Write-Ico (Join-Path $outDir 'vime.ico') $items

$tray = New-Icon 32 'app'
Save-Rgba $tray (Join-Path $outDir 'tray-vi.rgba')
$tray.Dispose()

$trayOff = New-Icon 32 'app-off'
Save-Rgba $trayOff (Join-Path $outDir 'tray-en.rgba')
$trayOff.Dispose()

"icons written to $outDir"
Get-ChildItem $outDir -File | Select-Object Name, Length
