# Draws Gracil's icons from the drawings of the marble in design/icon, in Windows 11's own neutral
# colors (ADR 0031): the icons of gracil.exe and its window in crates/gracil-ui/icons. The icon
# always contrasts with Windows: on a light taskbar or theme it is the dark version, on a dark one
# the light version.
#
#   scripts/icons.ps1
#
#   gracil-app-dark.ico    light Windows   dark tile, light support
#   gracil-app-light.ico   dark Windows    light tile, dark support
#   gracil-dev-dark.ico    gracil-dev-light.ico: the same for Gracil Dev, with an amber band
#                          that says "Dev" across the bottom (ADR 0082)
# Run it again only when the artwork or the colors change; the files are committed.

Add-Type -AssemblyName System.Drawing

$root = Split-Path $PSScriptRoot -Parent
$icons = Join-Path $root 'crates\gracil-ui\icons'
$images = Join-Path $root 'docs\images'

# Gracil Dev's band: a warm amber that reads on both tiles, with near-black letters.
$amber = '#F7A70A'
$amberInk = '#1A1A1A'

# A drawing of the marble: its support, then the marble, each with its outline and color.
function Drawing([string]$name) {
    $svg = [xml](Get-Content -Raw (Join-Path $root "design\icon\$name.svg"))
    $support, $sphere = $svg.svg.g.path
    @{ Support = $support; Sphere = $sphere }
}

# Windows 11's app backgrounds, each with the drawing that reads on it and its hairline edge.
$tones = @{
    dark  = @{ Tile = '#202020'; Drawing = (Drawing 'gracil-for-dark'); Edge = '#FFFFFF' }
    light = @{ Tile = '#F3F3F3'; Drawing = (Drawing 'gracil-for-light'); Edge = '#1A1A1A' }
}

function Color([string]$hex, [int]$alpha = 255) {
    $c = [System.Drawing.ColorTranslator]::FromHtml($hex)
    [System.Drawing.Color]::FromArgb($alpha, $c.R, $c.G, $c.B)
}

# An outline of the drawing in pixels: its coordinates (a 249 x 279 box centred on 124.5, 139.5)
# land in the middle of the tile, at `glyph` of their usual size on the 48 grid. It reads what the
# drawings use: M, L, Q, C and Z, with the positions separated by spaces.
function Outline([string]$drawn, [single]$px, [single]$glyph) {
    $k = $px / 48 * 0.245398773006 * $glyph
    $at = { param($x, $y) New-Object System.Drawing.PointF(($px / 2 + ($x - 124.5) * $k), ($px / 2 + ($y - 139.5) * $k)) }
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    foreach ($step in [regex]::Matches($drawn, '([A-Za-z])([^A-Za-z]*)')) {
        $n = [double[]]@(-split $step.Groups[2].Value)
        switch -CaseSensitive ($step.Groups[1].Value) {
            'M' { }
            'L' { $path.AddLine((& $at $x0 $y0), (& $at $n[0] $n[1])) }
            # A quadratic curve as the cubic Windows draws.
            'Q' {
                $cx, $cy, $x1, $y1 = $n
                $path.AddBezier((& $at $x0 $y0), (& $at ($x0 + 2 / 3 * ($cx - $x0)) ($y0 + 2 / 3 * ($cy - $y0))),
                    (& $at ($x1 + 2 / 3 * ($cx - $x1)) ($y1 + 2 / 3 * ($cy - $y1))), (& $at $x1 $y1))
            }
            'C' { $path.AddBezier((& $at $x0 $y0), (& $at $n[0] $n[1]), (& $at $n[2] $n[3]), (& $at $n[4] $n[5])) }
            'Z' { $path.CloseFigure() }
            default { throw "The drawing uses $_, which this script can't read." }
        }
        if ($n.Count) { $x0, $y0 = $n[-2..-1] }
    }
    $path
}

function Tile([single]$px, [single]$inset, [single]$radius) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $a = $inset; $b = $px - $inset; $d = 2 * $radius
    $path.AddArc($a, $a, $d, $d, 180, 90)
    $path.AddArc($b - $d, $a, $d, $d, 270, 90)
    $path.AddArc($b - $d, $b - $d, $d, $d, 0, 90)
    $path.AddArc($a, $b - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $path
}

# Gracil Dev's mark: an amber band across the bottom of the tile that says "Dev".
function Band($g, [int]$px) {
    $unit = $px / 48
    $x = 2 * $unit; $w = 44 * $unit; $h = 16 * $unit; $y = $px - $h - 2 * $unit; $d = 8 * $unit
    $band = New-Object System.Drawing.Drawing2D.GraphicsPath
    $band.AddArc($x, $y, $d, $d, 180, 90); $band.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $band.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $band.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $band.CloseFigure()
    $g.FillPath((New-Object System.Drawing.SolidBrush (Color $amber)), $band)
    $font = New-Object System.Drawing.Font('Segoe UI Variable Display', [single]($h * 0.72),
        [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $centred = New-Object System.Drawing.StringFormat
    $centred.Alignment = 'Center'; $centred.LineAlignment = 'Center'
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.DrawString('Dev', $font, (New-Object System.Drawing.SolidBrush (Color $amberInk)),
        (New-Object System.Drawing.RectangleF($x, ($y + 0.04 * $h), $w, $h)), $centred)
}

# One icon of `px` pixels. `rounded`: a free-standing rounded tile with a hairline edge, as on the
# taskbar; otherwise the tile fills the square and Windows shapes it.
function Picture([int]$px, $tone, [bool]$rounded, [bool]$dev = $false) {
    $bitmap = New-Object System.Drawing.Bitmap($px, $px, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $unit = $px / 48
    if ($rounded) {
        $tile = Tile $px (2 * $unit) (10 * $unit)
        $g.FillPath((New-Object System.Drawing.SolidBrush (Color $tone.Tile)), $tile)
        $edge = New-Object System.Drawing.Pen((Color $tone.Edge 46), [single][Math]::Max(1, $unit))
        $edge.Alignment = [System.Drawing.Drawing2D.PenAlignment]::Inset
        $g.DrawPath($edge, $tile)
        $glyph = 0.7
    } else {
        $g.Clear((Color $tone.Tile))
        $glyph = 0.74
    }
    foreach ($part in $tone.Drawing.Support, $tone.Drawing.Sphere) {
        $g.FillPath((New-Object System.Drawing.SolidBrush (Color $part.fill)), (Outline $part.d $px $glyph))
    }
    if ($dev) { Band $g $px }
    $g.Dispose()
    $bitmap
}

# An icon file holding the rounded tile at every size Windows asks for, each stored as PNG.
function Ico($tone, [string]$file, [bool]$dev = $false) {
    $sizes = 16, 20, 24, 32, 40, 48, 64, 256
    $images = foreach ($px in $sizes) {
        $bitmap = Picture $px $tone $true $dev
        $stream = New-Object System.IO.MemoryStream
        $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
        $bitmap.Dispose()
        , $stream.ToArray()
    }
    $out = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter($out)
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $side = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
        $w.Write([byte]$side); $w.Write([byte]$side); $w.Write([byte]0); $w.Write([byte]0)
        $w.Write([uint16]1); $w.Write([uint16]32)
        $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
        $offset += $images[$i].Length
    }
    foreach ($image in $images) { $w.Write($image) }
    $w.Flush()
    [System.IO.File]::WriteAllBytes((Join-Path $icons $file), $out.ToArray())
}

Ico $tones.dark 'gracil-app-dark.ico'
Ico $tones.light 'gracil-app-light.ico'
Ico $tones.dark 'gracil-dev-dark.ico' $true
Ico $tones.light 'gracil-dev-light.ico' $true

foreach ($tone in 'dark', 'light') {
    $bitmap = Picture 256 $tones[$tone] $true
    $behind = if ($tone -eq 'dark') { 'light' } else { 'dark' }
    $bitmap.Save((Join-Path $images "icon-on-$behind.png"))
    $bitmap.Dispose()
}
Write-Host "Icons drawn in $icons and $images"
