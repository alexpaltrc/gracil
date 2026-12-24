# Stages the files included in Gracil's installer. Pass -Dev to stage Gracil Dev.
# See docs/development/packaging.md.
#
# FFmpeg is the pinned build in scripts\ffmpeg.psd1; without -FFmpeg, the first folder on PATH
# holding executables with the pinned hashes is used. Exit codes are checked explicitly, as in
# check.ps1.
param(
    [string]$FFmpeg,
    [switch]$Dev
)

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$pin = Import-PowerShellDataFile (Join-Path $PSScriptRoot 'ffmpeg.psd1')

$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    Write-Error 'No workspace version found in Cargo.toml.'
    exit 1
}
$version = $Matches[1]

function Test-Pinned([string]$folder) {
    foreach ($pair in @(@('ffmpeg.exe', $pin.FFmpegSha256), @('ffprobe.exe', $pin.FFprobeSha256))) {
        $file = Join-Path $folder $pair[0]
        if (-not (Test-Path -LiteralPath $file)) { return $false }
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $pair[1]) { return $false }
    }
    return $true
}

if (-not $FFmpeg) {
    $FFmpeg = $env:PATH -split ';' | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ 'ffmpeg.exe')) } |
        Where-Object { Test-Pinned $_ } | Select-Object -First 1
}
if (-not $FFmpeg -or -not (Test-Pinned $FFmpeg)) {
    Write-Error "The pinned FFmpeg ($($pin.Build)) was not found. Download it from $($pin.Builder) and pass its bin folder with -FFmpeg."
    exit 1
}

if ($Dev) { cargo build --release -p gracil-ui --features dev } else { cargo build --release -p gracil-ui }
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$name = if ($Dev) { 'Gracil Dev' } else { 'Gracil' }

# Rebuild this edition's staging folder without touching the other edition.
$staging = Join-Path $root 'target\installer-files'
$layout = Join-Path $staging $name
if (Test-Path -LiteralPath $layout) {
    $resolved = (Resolve-Path -LiteralPath $layout).ProviderPath
    if ($resolved -ne [IO.Path]::GetFullPath($layout) -or (Get-Item -LiteralPath $layout).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
        throw "Unexpected staging folder: $resolved"
    }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
$licenses = Join-Path $layout 'licenses'
$tools = Join-Path $layout 'ffmpeg'
New-Item -ItemType Directory -Path $layout, $licenses, $tools | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'target\release\gracil.exe') -Destination $layout
Copy-Item -LiteralPath (Join-Path $FFmpeg 'ffmpeg.exe'), (Join-Path $FFmpeg 'ffprobe.exe') -Destination $tools
$utf8 = New-Object System.Text.UTF8Encoding $false

# FFmpeg's license, and where its source is (GPL section 6). The license is beside the bin folder
# of FFmpeg's own zip, or in the licenses folder when FFmpeg is taken from a Gracil folder.
$ffmpegLicense = @('LICENSE.txt', 'licenses\ffmpeg-license.txt') |
    ForEach-Object { Join-Path (Split-Path $FFmpeg -Parent) $_ } |
    Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if ($ffmpegLicense) {
    Copy-Item -LiteralPath $ffmpegLicense -Destination (Join-Path $licenses 'ffmpeg-license.txt')
}
$source = @"
Gracil runs FFmpeg as a separate program, from the ffmpeg folder. It is not part of Gracil.

FFmpeg build: $($pin.Build)
License:      $($pin.License) (ffmpeg-license.txt)
Built by:     $($pin.Builder) (build scripts and the sources of every library in it)
Source:       $($pin.Source)
"@
[System.IO.File]::WriteAllText((Join-Path $licenses 'ffmpeg-source.txt'), $source, $utf8)

# jpegli's cjpegli.exe compresses every photo (ADR 0034). Built from source when missing, and
# shipped next to gracil.exe with the licenses of jpegli and the libraries built into it.
$jpegli = Join-Path $root 'target\jpegli'
$cjpegli = Join-Path $jpegli 'build\tools\cjpegli.exe'
if (-not (Test-Path -LiteralPath $cjpegli)) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build-jpegli.ps1') | Out-Null
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $cjpegli)) {
        Write-Error 'cjpegli.exe could not be built; see scripts/build-jpegli.ps1.'
        exit 1
    }
}
Copy-Item -LiteralPath $cjpegli -Destination $layout
$notices = @(
    @('jpegli', 'LICENSE'),
    @('libjpeg-turbo', 'third_party\libjpeg-turbo\LICENSE.md'),
    @('libjpeg (Independent JPEG Group)', 'third_party\libjpeg-turbo\README.ijg'),
    @('Highway', 'third_party\highway\LICENSE'),
    @('libpng', 'third_party\libpng\LICENSE'),
    @('zlib', 'third_party\zlib\LICENSE'),
    @('skcms', 'third_party\skcms\LICENSE'),
    @('Little CMS', 'third_party\lcms\LICENSE')
) | ForEach-Object {
    "==== $($_[0]) ====`r`n`r`n" + (Get-Content -LiteralPath (Join-Path $jpegli $_[1]) -Raw)
}
[System.IO.File]::WriteAllText((Join-Path $licenses 'cjpegli-licenses.txt'), ($notices -join "`r`n`r`n"), $utf8)
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $licenses 'gracil-license.txt')
# The Rust libraries built into gracil.exe.
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'licenses.ps1') -Out (Join-Path $licenses 'rust-libraries.txt')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "$name $version ready in $layout"
