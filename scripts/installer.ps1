# Builds the Windows installer for a release on GitHub or for local Gracil Dev.
# -Version X.Y.Z downloads a published installer. See docs/development/packaging.md.
param(
    [Parameter(Mandatory, ParameterSetName='Published')]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version,
    [Parameter(Mandatory, ParameterSetName='Dev')]
    [switch]$Dev,
    [Parameter(Mandatory, ParameterSetName='ReleaseBuild')]
    [switch]$ReleaseBuild,
    [Parameter(ParameterSetName='Dev')]
    [Parameter(ParameterSetName='ReleaseBuild')]
    [string]$FFmpeg
)

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$work = Join-Path $root 'target\installer'
New-Item -ItemType Directory -Path $work -Force | Out-Null
if ($PSCmdlet.ParameterSetName -eq 'Published') {
    $asset = "Gracil-$Version-setup.exe"
    gh release download "v$Version" --pattern $asset --dir $work --clobber --repo alexpaltrc/gracil
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Output (Join-Path $work $asset)
    exit 0
}

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $iscc) {
    Write-Error 'Inno Setup 6 was not found: winget install JRSoftware.InnoSetup'
    exit 1
}

$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    Write-Error 'No workspace version found in Cargo.toml.'
    exit 1
}
$buildVersion = $Matches[1]
$name = 'Gracil'
$defines = @()
$arguments = @()
if ($Dev) {
    $buildVersion = "$buildVersion.$(git rev-list --count HEAD)"
    $name = 'Gracil Dev'
    $defines += '/DDev'
    $arguments += '-Dev'
}
if ($FFmpeg) { $arguments += @('-FFmpeg', $FFmpeg) }
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'stage-installer.ps1') @arguments | Out-Host
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$folder = Join-Path $root "target\installer-files\$name"
if (-not (Test-Path -LiteralPath (Join-Path $folder 'gracil.exe'))) {
    Write-Error "$folder has no gracil.exe."
    exit 1
}

& $iscc /Q @defines "/DSource=$folder" "/DVersion=$buildVersion" "/DOutput=$work" (Join-Path $PSScriptRoot 'installer.iss')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output (Join-Path $work "$name-$buildVersion-setup.exe")
