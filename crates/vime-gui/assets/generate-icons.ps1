# Generates the Vime app icon, the embedded .ico and the tray bitmaps.
#
# Everything is drawn with System.Drawing so the assets stay reproducible and
# crisp at small sizes (each size is supersampled, not just downscaled from one
# large bitmap).
#
#   powershell -ExecutionPolicy Bypass -File generate-icons.ps1
#
# Design: a bold letter V with round caps and a round vertex, split into two
# tones along the left stem - a bright yellow lit side and a deeper amber
# shaded side. The V sits on a red plate that fades diagonally from a lighter
# red in the top left corner to a deep red in the bottom right. With
# Vietnamese off the same layout flips to greys. The tray and the settings
# window header use the same V on a smaller solid-edged badge.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$outDir = Split-Path -Parent $MyInvocation.MyCommand.Path

$RED_TOP    = [System.Drawing.Color]::FromArgb(255, 244, 74, 58)  # plate, light corner
$RED_BOTTOM = [System.Drawing.Color]::FromArgb(255, 176, 30, 24)  # plate, dark corner
$YELLOW     = [System.Drawing.Color]::FromArgb(255, 255, 211, 77)  # lit side of the V
$AMBER      = [System.Drawing.Color]::FromArgb(255, 226, 160, 24)  # shaded side of the V
$GREY_TOP   = [System.Drawing.Color]::FromArgb(255, 168, 167, 162)  # off: plate, light corner
$GREY_BOTTOM= [System.Drawing.Color]::FromArgb(255, 108, 107, 103)  # off: plate, dark corner
$GREY_LIT   = [System.Drawing.Color]::FromArgb(255, 240, 239, 236)  # off: lit side of the V
$GREY_SHADE = [System.Drawing.Color]::FromArgb(255, 186, 185, 181)  # off: shaded side of the V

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

# A transparent canvas with smooth edges. The caller supersamples and scales
# down afterwards, so every size is drawn from scratch, never resampled.
function New-Canvas([single]$size) {
    $bmp = New-Object System.Drawing.Bitmap([int]$size, [int]$size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.Clear([System.Drawing.Color]::Transparent)
    return @($bmp, $g)
}

function Scale-Down([System.Drawing.Bitmap]$bmp, [int]$size) {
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

function Fill-RoundRect($g, [single]$x, [single]$y, [single]$w, [single]$h, [single]$r, $brush) {
    $p = New-RoundedRectPath $x $y $w $h $r
    $g.FillPath($brush, $p)
    $p.Dispose()
}

# The plate: a diagonal fade from the light colour in the top left corner to
# the dark colour in the bottom right.
function New-PlateBrush([single]$s, [System.Drawing.Color]$top, [System.Drawing.Color]$bottom) {
    $p1 = New-Object System.Drawing.PointF([single]0, [single]0)
    $p2 = New-Object System.Drawing.PointF($s, $s)
    return New-Object System.Drawing.Drawing2D.LinearGradientBrush($p1, $p2, $top, $bottom)
}

# The letter V: a thick polyline with round caps and a round join, so both
# tops and the vertex are rounded. The whole letter is painted in the shaded
# tone, then the left stem is painted again in the lit tone, which leaves the
# diagonal split between the two.
function Draw-LetterV($g, [single]$s, [single]$x0, [single]$y0, [single]$x1, [single]$y1, [single]$xv, [single]$yv, [single]$stroke, [System.Drawing.Color]$lit, [System.Drawing.Color]$shade) {
    $pen = New-Object System.Drawing.Pen($shade, $stroke)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $g.DrawLines($pen, @(
        (New-Object System.Drawing.PointF($x0, $y0)),
        (New-Object System.Drawing.PointF($xv, $yv)),
        (New-Object System.Drawing.PointF($x1, $y1))))
    $pen.Dispose()

    $pen2 = New-Object System.Drawing.Pen($lit, $stroke)
    $pen2.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen2.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen2.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $g.DrawLines($pen2, @(
        (New-Object System.Drawing.PointF($x0, $y0)),
        (New-Object System.Drawing.PointF($xv, $yv))))
    $pen2.Dispose()
}

# The app icon: the two-tone yellow V on a red plate that fades diagonally.
#   state 'vi' -> Vietnamese on: red plate, yellow V.
#   state 'en' -> Vietnamese off: grey plate, grey V.
function New-AppIcon([int]$size, [string]$state) {
    $s = [single]($size * 4)
    $cv = New-Canvas $s
    $bmp = $cv[0]; $g = $cv[1]

    if ($state -eq 'en') {
        $top = $GREY_TOP; $bottom = $GREY_BOTTOM; $lit = $GREY_LIT; $shade = $GREY_SHADE
    } else {
        $top = $RED_TOP; $bottom = $RED_BOTTOM; $lit = $YELLOW; $shade = $AMBER
    }

    $plate = New-PlateBrush $s $top $bottom
    Fill-RoundRect $g 0 0 $s $s ([single]($s * 0.235)) $plate
    $plate.Dispose()

    Draw-LetterV $g $s ([single]($s * 0.225)) ([single]($s * 0.175)) ([single]($s * 0.775)) ([single]($s * 0.175)) ([single]($s * 0.520)) ([single]($s * 0.815)) ([single]($s * 0.185)) $lit $shade

    $g.Dispose()
    if ($s -eq $size) { return $bmp }
    return Scale-Down $bmp $size
}

# The badge: the same V on a smaller badge, used for the tray and for the
# settings window header.
function New-BadgeIcon([int]$size, [string]$state) {
    $s = [single]($size * 4)
    $cv = New-Canvas $s
    $bmp = $cv[0]; $g = $cv[1]

    if ($state -eq 'en') {
        $top = $GREY_TOP; $bottom = $GREY_BOTTOM; $lit = $GREY_LIT; $shade = $GREY_SHADE
    } else {
        $top = $RED_TOP; $bottom = $RED_BOTTOM; $lit = $YELLOW; $shade = $AMBER
    }

    $plate = New-PlateBrush $s $top $bottom
    Fill-RoundRect $g 0 0 $s $s ([single]($s * 0.235)) $plate
    $plate.Dispose()

    Draw-LetterV $g $s ([single]($s * 0.265)) ([single]($s * 0.255)) ([single]($s * 0.735)) ([single]($s * 0.255)) ([single]($s * 0.520)) ([single]($s * 0.760)) ([single]($s * 0.150)) $lit $shade

    $g.Dispose()
    if ($s -eq $size) { return $bmp }
    return Scale-Down $bmp $size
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
    $bytes = New-Object byte[] ($data.Stride * $data.Height)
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

# The letter V keeps its shape at every size, so the app icon is the same
# design from 16 px up to 256 px.
$icoSizes = 16, 20, 24, 32, 48, 64, 128, 256
$items = @()
foreach ($s in $icoSizes) {
    $bmp = New-AppIcon $s 'vi'
    $payload = Get-DibBytes $bmp
    $items += @{ Size = $s; Bytes = $payload }
    if ($s -eq 256) { $bmp.Save((Join-Path $outDir 'vime-icon.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
}
Write-Ico (Join-Path $outDir 'vime.ico') $items

# The mark, used where the app icon would be too big: the settings window
# header.
$mark = New-BadgeIcon 256 'vi'
$mark.Save((Join-Path $outDir 'vime-mark.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$mark.Dispose()

# The app icon in its off state (grey V), kept next to the Vietnamese one so
# both states of the design live in the repo.
$appEn = New-AppIcon 256 'en'
$appEn.Save((Join-Path $outDir 'vime-icon-en.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$appEn.Dispose()

# The tray shows the badge: a red badge with a white V while Vietnamese is on,
# a grey badge with a white V while it is off. The same pair works on light
# and dark taskbars, so one set is enough. The 32 px PNG copies are only for
# icon-preview.html; the daemon embeds the .rgba files.
$tray = New-BadgeIcon 32 'vi'
Save-Rgba $tray (Join-Path $outDir 'tray-vi.rgba')
$tray.Save((Join-Path $outDir 'tray-vi.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$tray.Dispose()

$trayOff = New-BadgeIcon 32 'en'
Save-Rgba $trayOff (Join-Path $outDir 'tray-en.rgba')
$trayOff.Save((Join-Path $outDir 'tray-en.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$trayOff.Dispose()

"icons written to $outDir"
Get-ChildItem $outDir -File | Select-Object Name, Length
