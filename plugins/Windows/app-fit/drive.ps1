# Shared ownership check for opening, refreshing and removing a stream drive.
if ($token -notmatch '^[a-f0-9]{20}$') { exit 10 }
$base = Join-Path $env:LOCALAPPDATA 'Guesthouse\PlasmaDrives'
$state = Join-Path $base ($token + '.json')
$remote = 'Linux' + $token
$exe = Join-Path $env:ProgramFiles 'Guesthouse Plasma Tools\rclone.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) {
    $exe = Join-Path $env:ProgramFiles 'rclone\rclone.exe'
}
$saved = $null
$owned = $null
if (Test-Path -LiteralPath $state -PathType Leaf) {
    $saved = [IO.File]::ReadAllText($state) | ConvertFrom-Json
    $p = Get-Process -Id ([int]$saved.id) -ErrorAction SilentlyContinue
    if ($p -and $p.Path -eq $exe -and $p.SessionId -eq [Diagnostics.Process]::GetCurrentProcess().SessionId -and
        [string]$p.StartTime.ToFileTimeUtc() -eq $saved.birth -and $saved.drive -match '^[D-Z]:$') {
        $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)").CommandLine
        if ($cmd.Contains("mount ${remote}: $($saved.drive) ")) { $owned = $p }
    }
}

# A mount may have exited while we queried its command line.
if ($owned -and $owned.HasExited) { $owned = $null }

function Share-Tag($volume) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $key = ($volume.DisplayRoot.TrimEnd('\') -split '\\')[-1]
        [Convert]::ToBase64String($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($key)))
    } finally { $hash.Dispose() }
}
