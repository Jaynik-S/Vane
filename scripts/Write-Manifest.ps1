# Generate release.json and SHA256SUMS.txt from built release assets.
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$DistDir = 'dist',
    [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
if (!$OutDir) { $OutDir = $DistDir }
$cleanVersion = $Version.Trim().TrimStart('v', 'V')
if ($cleanVersion -notmatch '^\d+\.\d+\.\d+$') {
    throw "Expected semantic version X.Y.Z, got '$Version'."
}

$getMpv = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Get-Mpv.ps1') -Raw
if ($getMpv -notmatch 'mpv-dev-\$Arch-([^\s"]+)\.7z') {
    throw 'Could not extract libmpv build ID from scripts/Get-Mpv.ps1.'
}
$mpvBuild = $Matches[1]

$manifest = [ordered]@{
    version   = $cleanVersion
    mpv_build = $mpvBuild
}
$sums = [System.Collections.Generic.List[string]]::new()

foreach ($arch in 'x86_64', 'aarch64') {
    $exeName = "vane-$arch.exe"
    $zipName = "Vane-$arch.zip"
    $exePath = Join-Path $DistDir $exeName
    $zipPath = Join-Path $DistDir $zipName
    if (!(Test-Path -LiteralPath $exePath -PathType Leaf) -or !(Test-Path -LiteralPath $zipPath -PathType Leaf)) {
        continue
    }
    $exeHash = (Get-FileHash -LiteralPath $exePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $exeSize = (Get-Item -LiteralPath $exePath).Length
    $zipSize = (Get-Item -LiteralPath $zipPath).Length

    $manifest[$arch] = [ordered]@{
        exe        = $exeName
        exe_sha256 = $exeHash
        exe_size   = $exeSize
        zip        = $zipName
        zip_sha256 = $zipHash
        zip_size   = $zipSize
    }
    $sums.Add("$exeHash  $exeName")
    $sums.Add("$zipHash  $zipName")
}

if (!$manifest.Contains('x86_64') -and !$manifest.Contains('aarch64')) {
    throw "No release assets found in '$DistDir'."
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$manifestPath = Join-Path $OutDir 'release.json'
$sumsPath = Join-Path $OutDir 'SHA256SUMS.txt'
$json = $manifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($manifestPath, $json + "`n", [System.Text.UTF8Encoding]::new($false))
[System.IO.File]::WriteAllText($sumsPath, ($sums -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))
Write-Output $manifestPath
Write-Output $sumsPath
