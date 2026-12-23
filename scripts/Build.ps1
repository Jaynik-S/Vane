# Build a runnable directory and a matching ZIP. No system changes.
param(
    [ValidateSet('native','aarch64','x86_64')][string]$Arch = 'native',
    [switch]$WithFFmpeg
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$oldPath = $env:Path
$oldCargo = $env:CARGO_HOME
$oldRustup = $env:RUSTUP_HOME
Push-Location $root
try {
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue) -and (Test-Path '.tools\cargo\bin\cargo.exe')) {
        $env:CARGO_HOME = "$root\.tools\cargo"
        $env:RUSTUP_HOME = "$root\.tools\rustup"
        $llvm = Get-ChildItem '.tools\llvm-mingw-*\bin' -Directory | Select-Object -First 1
        $env:Path = "$env:CARGO_HOME\bin;$($llvm.FullName);$env:Path"
    }
    $hostLine = rustc.exe -vV | Select-String '^host: (.+)$'
    if (!$hostLine) { throw 'Install Rust for Windows with rustup.' }
    $hostTriple = $hostLine.Matches[0].Groups[1].Value
    $hostArch, $platform = $hostTriple -split '-', 2
    if ($Arch -eq 'native') { $Arch = $hostArch }
    $target = "$Arch-$platform"
    $targetDir = Join-Path $root 'target'
    $buildArgs = @('build', '--locked', '--release', '--target-dir', $targetDir)
    if ($target -ne $hostTriple) {
        $buildArgs += @('--target', $target)
        $targetDir = Join-Path $targetDir $target
    }
    cargo.exe @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "Build failed for $target" }

    & "$PSScriptRoot\Get-Mpv.ps1" -Arch $Arch
    $name = "Vane-$Arch"
    if ($WithFFmpeg) { $name += '-with-ffmpeg' }
    $out = Join-Path $root "dist\$name"
    $standaloneExe = $null
    if (!$WithFFmpeg) {
        $standaloneExe = Join-Path $root "dist\vane-$Arch.exe"
        New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist') | Out-Null
        Copy-Item -LiteralPath "$targetDir\release\vane.exe" -Destination $standaloneExe -Force
    }
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    $files = @("$targetDir\release\vane.exe", "$root\runtime\$Arch\libmpv-2.dll", "$root\README.md")
    $files += @("$PSScriptRoot\Register-Vane.cmd", "$PSScriptRoot\Unregister-Vane.cmd", "$PSScriptRoot\Register-Vane.ps1", "$root\ARCHITECTURE.md")
    if ($WithFFmpeg) {
        $files += (Get-Command ffmpeg.exe -CommandType Application -ErrorAction Stop).Source
    }
    foreach ($file in $files) { Copy-Item -LiteralPath $file -Destination $out -Force }
    $members = foreach ($file in $files) { Join-Path $out (Split-Path $file -Leaf) }
    $assets = Join-Path $out 'assets'
    New-Item -ItemType Directory -Force -Path $assets | Out-Null
    Copy-Item -LiteralPath "$root\assets\player.png" -Destination $assets -Force
    Compress-Archive -LiteralPath $members -DestinationPath "$out.zip" -Force
    # Include only the documented screenshot, even if dist contains other files.
    $zip = [IO.Compression.ZipFile]::Open("$out.zip", 'Update')
    try {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, "$assets\player.png", 'assets/player.png')
    } finally {
        $zip.Dispose()
    }
    Write-Output "$out\vane.exe"
    Write-Output "$out.zip"
    if ($standaloneExe) { Write-Output $standaloneExe }
} finally {
    Pop-Location
    $env:Path = $oldPath
    $env:CARGO_HOME = $oldCargo
    $env:RUSTUP_HOME = $oldRustup
}
