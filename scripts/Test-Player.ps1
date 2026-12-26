# Native integration check. Opens three short-lived windows without sending
# input to the desktop or any application other than the child under test.
param([Parameter(Mandatory)][string]$Player)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Player).Path
$ffmpeg = Join-Path (Split-Path -Parent $exe) 'ffmpeg.exe'
if (!(Test-Path -LiteralPath $ffmpeg)) { $ffmpeg = (Get-Command ffmpeg.exe).Source }
if (!('VaneTest' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class VaneTest {
    [DllImport("user32.dll")]
    public static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr key, IntPtr data);
}
'@
}
function Send-PlayerKey([int]$Key) {
    if (![VaneTest]::PostMessageW($window, 0x100, $Key, 0)) { throw "Cannot post key $Key" }
    [void][VaneTest]::PostMessageW($window, 0x101, $Key, 0)
}

$dir = Join-Path ([IO.Path]::GetTempPath()) ("vane-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
$previousLog = $env:VANE_MPV_LOG
try {
    foreach ($ext in 'mp4', 'mkv', 'mov') {
        $video = Join-Path $dir "test clip.$ext"
        $log = Join-Path $dir "$ext.log"
        $env:VANE_MPV_LOG = $log
        & $ffmpeg -v error -nostdin -n -f lavfi -i 'testsrc2=s=640x360:r=30' -f lavfi -i 'anullsrc=r=48000:cl=stereo' -t 25 -c:v libx264 -preset ultrafast -g 30 -c:a aac $video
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
                [void][VaneTest]::PostMessageW($window, 0x112, 0xF000, 0)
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
            # A successful rate command alone doesn't prove playback advances.
            # Resume at 4x, pause again, then use a relative seek to have mpv
            # log the resulting media position while the player stays paused.
            $elapsed = [Diagnostics.Stopwatch]::StartNew()
            Send-PlayerKey 32
            Start-Sleep -Milliseconds 4000
            Send-PlayerKey 32
            $elapsed.Stop()
            Start-Sleep -Milliseconds 200
            Send-PlayerKey 39
            Start-Sleep -Milliseconds 400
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
        foreach ($forbidden in 'Static surface pool size exceeded', 'Error while decoding frame') {
            if ($trace -match $forbidden) { throw "Unexpected $forbidden in $log" }
        }
        $positions = [regex]::Matches($trace, 'playback restart complete @ ([\d.]+),.*video=playing \(paused\)') |
            ForEach-Object { [double]::Parse($_.Groups[1].Value, [cultureinfo]::InvariantCulture) }
        if ($positions.Count -lt 3) { throw "Missing paused seek positions in $log" }
        if ([math]::Abs($positions[-3] - $positions[-2] - 5) -gt 0.1) { throw "Wrong rewind distance in $log" }
        $rate = ($positions[-1] - 5 - $positions[-2]) / $elapsed.Elapsed.TotalSeconds
        if ([math]::Abs($rate - 4) -gt 0.4) { throw "Unexpected playback rate $rate in $log" }
        Write-Output "$ext passed playback, pause, seeking, 4x (measured $([math]::Round($rate,2))x), and clean shutdown."
        Remove-Item -LiteralPath $video, $log
    }
    Remove-Item -LiteralPath $dir
} finally {
    $env:VANE_MPV_LOG = $previousLog
}
