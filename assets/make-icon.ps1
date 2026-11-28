# Draws this app's icon and writes, next to this script:
#   app.ico            the app icon: rounded tile, multi-size PNG-in-ICO
#   store-logo.png     the Store's 1:1 logo, 1080 px, full-bleed square
#   icon-preview.png   the tile at 256 px, to look at
#   icon-preview-32.png  the tile at 32 px, to check it still reads when small
#   icon-64.rgba       the window icon, read by src/app.rs at compile time
#
#   pwsh -NoProfile -File assets/make-icon.ps1
#
# The build stage owns the two colours and Draw-Mark below. Everything under
# "Factory plumbing" stays as it is.

Add-Type -AssemblyName System.Drawing

# The tile, top-left to bottom-right: the app's accent, kept within a shade
# so it reads as flat. The mark on top carries the tones.
$TileTop    = [System.Drawing.Color]::FromArgb(255, 202, 46, 108)
$TileBottom = [System.Drawing.Color]::FromArgb(255, 188, 36, 98)

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $d = [math]::Min($r * 2, [math]::Min($w, $h))
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

function Draw-Mark($g, [single]$left, [single]$top, [single]$size) {
    # A laid-out publication page (headline band, picture, text) with an amber
    # "convert" badge: the page is what you have, the arrow is what the app does.
    function P([single]$u, [single]$v) { [System.Drawing.PointF]::new($left + $u * $size, $top + $v * $size) }
    function B([int]$r, [int]$gr, [int]$b) { [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(255, $r, $gr, $b)) }
    function FillR($brush, [single]$u, [single]$v, [single]$w, [single]$h) { $g.FillRectangle($brush, $left + $u * $size, $top + $v * $size, $w * $size, $h * $size) }
    function C($brush, [single]$u, [single]$v, [single]$r) { $g.FillEllipse($brush, $left + ($u - $r) * $size, $top + ($v - $r) * $size, 2 * $r * $size, 2 * $r * $size) }
    $white = B 255 255 255
    $deep = B 122 16 60      # headline band and arrow
    $mid = B 214 82 136      # picture
    $soft = B 240 178 202    # text lines
    $fold = B 246 206 221    # the turned corner
    $amber = B 255 190 46
    $tile = B 195 41 103     # same as the tile, for the gap round the badge

    # Page with a turned corner.
    $g.FillPolygon($white, [System.Drawing.PointF[]]@((P 0.04 0.0), (P 0.56 0.0), (P 0.76 0.20), (P 0.76 1.0), (P 0.04 1.0)))
    $g.FillPolygon($fold, [System.Drawing.PointF[]]@((P 0.56 0.0), (P 0.76 0.20), (P 0.56 0.20)))
    # Headline band, picture, text beside and under it.
    FillR $deep 0.13 0.12 0.36 0.11
    FillR $mid 0.13 0.31 0.26 0.26
    FillR $soft 0.45 0.31 0.22 0.07
    FillR $soft 0.45 0.43 0.22 0.07
    FillR $soft 0.13 0.65 0.30 0.07
    FillR $soft 0.13 0.78 0.22 0.07
    # Convert badge, bottom right, with a gap of tile colour round it.
    C $tile 0.74 0.74 0.31
    C $amber 0.74 0.74 0.26
    FillR $deep 0.60 0.70 0.17 0.08
    $g.FillPolygon($deep, [System.Drawing.PointF[]]@((P 0.75 0.60), (P 0.90 0.74), (P 0.75 0.88)))
    foreach ($b in $white, $deep, $mid, $soft, $fold, $amber, $tile) { $b.Dispose() }
}

# ------------------------------------------------------- Factory plumbing

function New-IconBitmap([int]$size, [bool]$rounded) {
    $bmp = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = [single]$size
    $brush = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        [System.Drawing.PointF]::new(0, 0), [System.Drawing.PointF]::new($s, $s), $TileTop, $TileBottom)
    if ($rounded) { $g.FillPath($brush, (New-RoundRect 0 0 $s $s ($s * 0.22))) }
    else { $g.FillRectangle($brush, 0, 0, $s, $s) }
    # The mark sits in the middle 60% of the tile, or 50% of the full-bleed
    # logo, which the Store crops and overlays more tightly.
    $span = if ($rounded) { 0.60 } else { 0.50 }
    $markSize = $s * $span
    $origin = ($s - $markSize) / 2
    Draw-Mark $g ([single]$origin) ([single]$origin) ([single]$markSize)
    $g.Dispose()
    $bmp
}

function Get-Scaled([int]$size) {
    # Draw large and scale down so small sizes stay smooth.
    $big = New-IconBitmap ([math]::Max($size * 4, 256)) $true
    $small = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($small)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($big, 0, 0, $size, $size)
    $g.Dispose(); $big.Dispose()
    $small
}

function Get-PngBytes($bmp) {
    $ms = [IO.MemoryStream]::new()
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    , $ms.ToArray()
}

$out = $PSScriptRoot
$png = [System.Drawing.Imaging.ImageFormat]::Png

$logo = New-IconBitmap 1080 $false
$logo.Save((Join-Path $out 'store-logo.png'), $png); $logo.Dispose()
foreach ($preview in @(@(256, 'icon-preview.png'), @(32, 'icon-preview-32.png'))) {
    $bmp = Get-Scaled $preview[0]
    $bmp.Save((Join-Path $out $preview[1]), $png); $bmp.Dispose()
}

# The window's own icon (title bar and taskbar), compiled into the exe as raw
# RGBA: 64 x 64, four bytes a pixel.
$win = Get-Scaled 64
$rgba = [byte[]]::new(64 * 64 * 4)
for ($y = 0; $y -lt 64; $y++) {
    for ($x = 0; $x -lt 64; $x++) {
        $c = $win.GetPixel($x, $y); $i = ($y * 64 + $x) * 4
        $rgba[$i] = $c.R; $rgba[$i + 1] = $c.G; $rgba[$i + 2] = $c.B; $rgba[$i + 3] = $c.A
    }
}
$win.Dispose()
[IO.File]::WriteAllBytes((Join-Path $out 'icon-64.rgba'), $rgba)

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($size in $sizes) {
    $bmp = Get-Scaled $size
    $bytes = Get-PngBytes $bmp
    $bmp.Dispose()
    , $bytes
}
$stream = [IO.MemoryStream]::new()
$w = [IO.BinaryWriter]::new($stream)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($bytes in $images) { $w.Write($bytes) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $out 'app.ico'), $stream.ToArray())
Write-Host "Wrote app.ico, store-logo.png, icon-preview.png and icon-preview-32.png to $out"
