# Draws the pictures of Gracil's window that the README shows, docs/images/gracil.png and
# docs/images/list.png: the interface's own tests draw the window off the screen, in English, with
# eight landscapes this script draws as its files. No one's photos are in them.
#
#   scripts/readme-images.ps1
#
# Run it again when the interface changes how it looks; the pictures are committed.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Split-Path $PSScriptRoot -Parent
$images = Join-Path $root 'docs\images'

function Color([string]$hex) { [System.Drawing.ColorTranslator]::FromHtml($hex) }

# Each landscape: its height, the sky from top to bottom, the sun, three hills from far to near,
# and where the sun is and its radius.
$landscapes = @(
    @(800, '#FF9A62', '#FFD9A0', '#FFF3D6', '#C95D63', '#8E3B5E', '#4A2545', 0.70, 0.45, 70),
    @(675, '#4DA3E8', '#BFE3FA', '#FFFFFF', '#6FA8A0', '#3F7F72', '#1F4F4A', 0.25, 0.25, 46),
    @(900, '#F6B7C6', '#FDE7DC', '#FFF7EC', '#A98BC0', '#6F5A9E', '#3C3569', 0.50, 0.50, 80),
    @(800, '#0E1B3C', '#33508F', '#F2EBCF', '#253A6B', '#182850', '#0B1430', 0.75, 0.22, 34),
    @(675, '#F2C14E', '#F9E3A8', '#FFFBEA', '#D98E4A', '#A85F36', '#5F3324', 0.30, 0.40, 58),
    @(800, '#2B6E8F', '#8CC7D0', '#F7F3DF', '#2F8F83', '#1E665F', '#0F3E3D', 0.60, 0.35, 44),
    @(675, '#E4572E', '#F5A65B', '#FFE9C7', '#7E2A3B', '#54203A', '#2B142B', 0.45, 0.55, 90),
    @(900, '#9BC4E2', '#E8F1F5', '#FFFFFF', '#8DB48E', '#5C8D61', '#2F5D3B', 0.80, 0.30, 40)
)

function Landscape([int]$i, [string]$file) {
    $height, $top, $bottom, $sun, $far, $middle, $near, $x, $y, $radius = $landscapes[$i]
    $width = 1200
    $bitmap = New-Object System.Drawing.Bitmap($width, $height)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = 'AntiAlias'
    $all = New-Object System.Drawing.Rectangle(0, 0, $width, $height)
    $sky = New-Object System.Drawing.Drawing2D.LinearGradientBrush($all, (Color $top), (Color $bottom), 90.0)
    $g.FillRectangle($sky, $all)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (Color $sun)),
        ($width * $x - $radius), ($height * $y - $radius), (2 * $radius), (2 * $radius))
    $hills = $far, $middle, $near
    for ($hill = 0; $hill -lt 3; $hill++) {
        $base = $height * (0.55 + 0.15 * $hill)
        $points = New-Object 'System.Collections.Generic.List[System.Drawing.PointF]'
        $points.Add((New-Object System.Drawing.PointF(0, $height)))
        for ($at = 0; $at -le $width; $at += 10) {
            $wide = [Math]::Sin($at / (170.0 - 20 * $hill) + $i * 1.7 + $hill * 2.1)
            $small = [Math]::Sin($at / (63.0 + 9 * $hill) + $i + $hill)
            $points.Add((New-Object System.Drawing.PointF($at, ($base - $height * (0.09 * $wide + 0.045 * $small)))))
        }
        $points.Add((New-Object System.Drawing.PointF($width, $height)))
        $g.FillPolygon((New-Object System.Drawing.SolidBrush (Color $hills[$hill])), $points.ToArray())
    }
    $g.Dispose()
    $bitmap.Save($file)
    $bitmap.Dispose()
}

# The windows side by side, each with Windows 11's rounded corners and a thin edge.
function Compose([string[]]$windows, [string]$file) {
    $width = 880; $height = 960; $gap = 48; $pad = 8; $d = 32
    $bitmap = New-Object System.Drawing.Bitmap(
        ($windows.Count * $width + ($windows.Count - 1) * $gap + 2 * $pad), ($height + 2 * $pad))
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = 'AntiAlias'
    for ($i = 0; $i -lt $windows.Count; $i++) {
        $saved = [System.Drawing.Image]::FromFile($windows[$i])
        $window = New-Object System.Drawing.Bitmap $saved
        $saved.Dispose()
        $window.SetResolution(96, 96)
        $x = $pad + $i * ($width + $gap); $y = $pad
        $edge = New-Object System.Drawing.Drawing2D.GraphicsPath
        $edge.AddArc($x, $y, $d, $d, 180, 90)
        $edge.AddArc($x + $width - $d, $y, $d, $d, 270, 90)
        $edge.AddArc($x + $width - $d, $y + $height - $d, $d, $d, 0, 90)
        $edge.AddArc($x, $y + $height - $d, $d, $d, 90, 90)
        $edge.CloseFigure()
        $brush = New-Object System.Drawing.TextureBrush $window
        $brush.TranslateTransform($x, $y)
        $g.FillPath($brush, $edge)
        $g.DrawPath((New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(60, 0, 0, 0), 2)), $edge)
        $window.Dispose()
    }
    $g.Dispose()
    $bitmap.Save($file)
    $bitmap.Dispose()
}

$work = Join-Path ([System.IO.Path]::GetTempPath()) "gracil-readme-$([guid]::NewGuid())"
New-Item -ItemType Directory $work | Out-Null
$settings = @{
    GRACIL_CAPTURES = $work; GRACIL_PICTURES = $work
    GRACIL_LANGUAGE = 'en'; GRACIL_ONLY = 'claro-200'
}
$before = @{}
foreach ($name in $settings.Keys) { $before[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    for ($i = 0; $i -lt $landscapes.Count; $i++) { Landscape $i (Join-Path $work "$i.png") }
    foreach ($name in $settings.Keys) { [Environment]::SetEnvironmentVariable($name, $settings[$name]) }
    cargo test --quiet --manifest-path (Join-Path $root 'Cargo.toml') -p gracil-ui captures -- --ignored
    if ($LASTEXITCODE -ne 0) { throw "The window could not be drawn." }
    $window = { param($moment) Join-Path $work "claro-200-$moment.png" }
    Compose @((& $window '2-comprimiendo'), (& $window '5-elegir'), (& $window '6-final')) (Join-Path $images 'gracil.png')
    Compose @(, (& $window '7-final-con-error')) (Join-Path $images 'list.png')
} finally {
    foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
    Remove-Item -Recurse -Force $work
}
Write-Host "Pictures drawn in $images"
