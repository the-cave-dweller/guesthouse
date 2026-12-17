# Optional read-only stream drive. Only the interactive user owns the drive.
# The per-session share URL stays out of command lines and files.
$route = Join-Path $env:LOCALAPPDATA "Guesthouse\Plasma\$token\stream.txt"
function Stop-LargeDrive {
    Remove-Item -LiteralPath $route -ErrorAction SilentlyContinue
    if ($owned) {
        # This is a read-only mount with no dirty file cache or writeback.
        $null = $owned.Handle
        if (!$owned.HasExited) { $owned.Kill(); $null = $owned.WaitForExit(1800) }
    }
    if ($saved) { Remove-Item -LiteralPath $state -ErrorAction SilentlyContinue }
}
if ($data.remove -eq $true) { Stop-LargeDrive; exit 0 }
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { exit 11 }
if (!(Test-Path 'HKLM:\SOFTWARE\WOW6432Node\WinFsp')) { exit 12 }
$roles = @($data.roles | Sort-Object -Unique)
if (!$roles.Count -or $roles.Count -gt 72 -or @($roles | Where-Object { $_ -cnotmatch '^[\p{L}\p{Nd}][\p{L}\p{M}\p{Nd} _-]{0,63}(?<! )\z' }).Count) { exit 13 }
$drives = @(Find-SharedVolume)
if ($drives.Count -ne 1 -or $data.request -notmatch '^[a-f0-9]{32}$') { exit 14 }
$note = Join-Path $drives[0].Root ('GH-' + $data.request + '.txt')
$key = ($drives[0].DisplayRoot.TrimEnd('\') -split '\\')[-1]
$hash = [Security.Cryptography.SHA256]::Create()
$fingerprint = [Convert]::ToBase64String($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes('disk/' + $key + '/' + ($roles -join ','))))
function Confirm-Drive {
    if ([IO.File]::Exists((Join-Path (Split-Path $route) 'channel.txt'))) {
        $mount = if ($owned -and !$owned.HasExited) { $owned } else { $child }
        [IO.File]::WriteAllLines($route, [string[]]@($drive, $mount.Id, $mount.StartTime.ToFileTimeUtc()))
    }
    [IO.File]::WriteAllText($note, ('ready ' + $drive))
}
if ($owned -and $saved.fingerprint -eq $fingerprint -and $saved.share -ceq (Share-Tag $drives[0]) -and [IO.Directory]::Exists($saved.drive + '\')) { $drive = $saved.drive; Confirm-Drive; exit 0 }
Stop-LargeDrive
$used = [IO.Directory]::GetLogicalDrives()
$letter = @('LMNOPQRSTUVWXYKJIHGFEDZ'.ToCharArray() | Where-Object { $used -notcontains "$($_):\" })[0]
if (!$letter) { exit 16 }
$drive = "$($letter):"
$start = New-Object Diagnostics.ProcessStartInfo
$start.FileName = $exe
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.WorkingDirectory = Split-Path $exe
foreach ($k in @($start.EnvironmentVariables.Keys)) {
    if ($k -like 'RCLONE_*' -or $k -match '^(HTTP|HTTPS|ALL)_PROXY$') { $start.EnvironmentVariables.Remove($k) }
}
$prefix = 'RCLONE_CONFIG_' + $remote.ToUpperInvariant()
$start.EnvironmentVariables[$prefix + '_TYPE'] = 'webdav'
$start.EnvironmentVariables[$prefix + '_URL'] = "http://10.0.2.4/$key/"
$start.EnvironmentVariables[$prefix + '_VENDOR'] = 'other'
$start.EnvironmentVariables['NO_PROXY'] = '10.0.2.4'
# Keep WinFsp in disk mode. Legacy Media Player (x86) rejects
# the network volume path, even for small files. Include the mode
# in the fingerprint so an existing network mount is replaced.
# Apply the display name at the next natural mount. Renaming should
# never invalidate a live stream or change the identity of the share.
$label = if ((Get-UICulture).TwoLetterISOLanguageName -eq 'es') { 'Carpetas de Linux' } else { 'Linux folders' }
$start.Arguments = "mount ${remote}: $drive --config NUL --read-only --vfs-cache-mode off --buffer-size 1M --vfs-read-chunk-size 2M --vfs-read-chunk-size-limit 8M --dir-cache-time 5s --poll-interval 0 --volname " + ('"{0}"' -f $label)
foreach ($role in $roles) { $start.Arguments += ' --include "/' + $role + '/**"' }
$null = [IO.Directory]::CreateDirectory($base)
$child = [Diagnostics.Process]::Start($start)
try {
    $record = @{ id=$child.Id; birth=[string]$child.StartTime.ToFileTimeUtc(); drive=$drive; fingerprint=$fingerprint; share=(Share-Tag $drives[0]) }
    [IO.File]::WriteAllText($state, ($record | ConvertTo-Json -Compress))
    for ($i=0; $i -lt 28; $i++) {
        if ($child.HasExited) { break }
        if ([IO.Directory]::GetLogicalDrives() -contains ($drive + "\")) { Confirm-Drive; exit 0 }
        Start-Sleep -Milliseconds 125
    }
    throw 'Drive unavailable'
} catch {
    if (!$child.HasExited) { $child.Kill() }
    Remove-Item -LiteralPath $state -ErrorAction SilentlyContinue
    exit 17
}
