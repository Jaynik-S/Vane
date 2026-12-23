param([switch]$Unregister)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'vane.exe'
$command = '"{0}" "%1"' -f $exe
$extensions = '.mp4 .mkv .mov .webm .avi .wmv .m4v .mpeg .mpg .ts .mts .m2ts .flv .ogv .3gp'.Split(' ')
$root = [Microsoft.Win32.Registry]::CurrentUser
$classes = 'Software\Classes'
$prog = 'Vane.Video'
$app = "$classes\Applications\vane.exe"
$caps = 'Software\Vane\Capabilities'
$registered = 'Software\RegisteredApplications'

function Set-VaneValue($path, $name, $value) {
    $key = $root.CreateSubKey($path)
    try { $key.SetValue($name, $value) } finally { $key.Close() }
}

function Remove-VaneValue($path, $name) {
    $key = $root.OpenSubKey($path, $true)
    if ($key) {
        try { $key.DeleteValue($name, $false) } finally { $key.Close() }
    }
}

if ($Unregister) {
    # An older portable copy must not unregister a newer one.
    if ([Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\$classes\$prog\shell\open\command", '', '') -ne $command) {
        Write-Host 'This copy is not registered.'
        return
    }
    foreach ($ext in $extensions) {
        Remove-VaneValue "$classes\$ext\OpenWithProgids" $prog
    }
    Remove-VaneValue $registered 'Vane'
    foreach ($path in "$classes\$prog", $app, $caps) {
        $root.DeleteSubKeyTree($path, $false)
    }
    Write-Host 'Vane registration removed.'
} else {
    foreach ($file in 'vane.exe', 'libmpv-2.dll') {
        if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $file) -PathType Leaf)) {
            throw "Missing $file. Extract the entire ZIP before registering."
        }
    }
    Set-VaneValue "$classes\$prog" '' 'Vane video'
    Set-VaneValue "$classes\$prog\DefaultIcon" '' ('"{0}",0' -f $exe)
    Set-VaneValue "$classes\$prog\shell\open\command" '' $command
    Set-VaneValue $app 'FriendlyAppName' 'Vane'
    Set-VaneValue "$app\shell\open\command" '' $command
    Set-VaneValue $caps 'ApplicationName' 'Vane'
    Set-VaneValue $caps 'ApplicationDescription' 'Play local videos and save clips.'
    foreach ($ext in $extensions) {
        Set-VaneValue "$app\SupportedTypes" $ext ''
        Set-VaneValue "$classes\$ext\OpenWithProgids" $prog ''
        Set-VaneValue "$caps\FileAssociations" $ext $prog
    }
    Set-VaneValue $registered 'Vane' $caps
    Write-Host 'Vane is registered. Choose it in Settings > Apps > Default apps.'
}

if (!('Vane.VaneShell' -as [type])) {
    Add-Type -Name VaneShell -Namespace Vane -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);
"@
}
[Vane.VaneShell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
