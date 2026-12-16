# Fetch the libmpv distribution for the selected target. No system installation.
param([Parameter(Mandatory)][ValidateSet('aarch64', 'x86_64')][string]$Arch)

$ErrorActionPreference = 'Stop'
$checksums = @{
    aarch64 = '2d6c2be4386b90a7f93340df0382272b16769849e1002a055a85dbc7a31786d9'
    x86_64  = '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5'
}
$folder = Join-Path $PSScriptRoot "..\runtime\$Arch"
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$name = "mpv-dev-$Arch-20261210-git-afd386480c.7z"
$archive = Join-Path $folder $name
if (!(Test-Path -LiteralPath $archive) -or (Get-FileHash -LiteralPath $archive).Hash -ne $checksums[$Arch]) {
    $url = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/$name"
    curl.exe -fsSL --retry 3 $url -o $archive
    if ($LASTEXITCODE -ne 0) { throw 'Could not download libmpv' }
    if ((Get-FileHash -LiteralPath $archive).Hash -ne $checksums[$Arch]) { throw 'Invalid libmpv checksum' }
}
if (Get-Command 7z.exe -ErrorAction SilentlyContinue) {
    7z.exe x -y "-o$folder" $archive | Out-Null
} else {
    tar.exe -xf $archive -C $folder
}
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath "$folder\libmpv-2.dll")) {
    throw 'Could not unpack libmpv. Install 7-Zip and try again.'
}
