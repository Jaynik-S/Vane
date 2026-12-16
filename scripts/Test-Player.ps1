# Native integration check. Opens three short-lived windows without sending
# input to the desktop or any application other than the child under test.
param([Parameter(Mandatory)][string]$Player)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Player).Path
$ffmpeg = Join-Path (Split-Path -Parent $exe) 'ffmpeg.exe'
if (!(Test-Path -LiteralPath $ffmpeg)) { $ffmpeg = (Get-Command ffmpeg.exe).Source }
if (!('KiteTest' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class KiteTest {
    [DllImport("user32.dll")]
    public static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr key, IntPtr data);
}
'@
}
function Send-PlayerKey([int]$Key) {
    if (![KiteTest]::PostMessageW($window, 0x100, $Key, 0)) { throw "Cannot post key $Key" }
    [void][KiteTest]::PostMessageW($window, 0x101, $Key, 0)
}

$dir = Join-Path ([IO.Path]::GetTempPath()) ("kite-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
$previousLog = $env:KITE_MPV_LOG
try {
    foreach ($ext in 'mp4', 'mkv', 'mov') {
        $video = Join-Path $dir "test clip.$ext"
        $log = Join-Path $dir "$ext.log"
        $env:KITE_MPV_LOG = $log
        & $ffmpeg -v error -nostdin -n -f lavfi -i 'testsrc2=s=640x360:r=30' -t 20 -c:v libx264 -preset ultrafast $video
        if ($LASTEXITCODE) { throw 'Cannot create test video' }
        $child = Start-Process -FilePath $exe -ArgumentList ('"' + $video + '"') -PassThru
        try {
            $deadline = [DateTime]::UtcNow.AddSeconds(12)
            do {
                Start-Sleep -Milliseconds 100
                $child.Refresh()
                if ($child.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw "Playback did not start. See $dir" }
                $window = $child.MainWindowHandle
            } until ($window -ne [IntPtr]::Zero -and (Test-Path -LiteralPath $log) -and
                (Select-String -LiteralPath $log -SimpleMatch 'playback restart complete' -Quiet))
            if ($ext -eq 'mkv') {
                # Exercise the Win32 sizing loop while mpv posts time updates.
                [void][KiteTest]::PostMessageW($window, 0x112, 0xF000, 0)
                Start-Sleep -Milliseconds 150
                Send-PlayerKey 39
                Start-Sleep -Milliseconds 650
                Send-PlayerKey 27
                Start-Sleep -Milliseconds 200
            }
            Send-PlayerKey 32 # Space
            Start-Sleep -Milliseconds 200
            Send-PlayerKey 39 # Right
            Start-Sleep -Milliseconds 300
            Send-PlayerKey 37 # Left
            Start-Sleep -Milliseconds 300
            # Post a burst faster than asynchronous rate notifications arrive.
            foreach ($step in 1..7) { Send-PlayerKey 187 }
            Start-Sleep -Milliseconds 350
        } finally {
            if (!$child.HasExited) {
                [void]$child.CloseMainWindow()
                if (!$child.WaitForExit(5000)) { throw "Player did not shut down. See $dir" }
            }
        }
        if ($child.ExitCode -ne 0) { throw "Player exited with $($child.ExitCode)" }
        $trace = Get-Content -LiteralPath $log -Raw
        foreach ($pattern in 'VO: \[gpu\]', 'target="5\.000000"', 'target="-5\.000000"', 'video=playing \(paused\)', 'speed=4 -> 1') {
            if ($trace -notmatch $pattern) { throw "Missing $pattern in $log" }
        }
        Write-Output "$ext passed playback, pause, seeking, 4x, and clean shutdown."
        Remove-Item -LiteralPath $video, $log
    }
    Remove-Item -LiteralPath $dir
} finally {
    $env:KITE_MPV_LOG = $previousLog
}
