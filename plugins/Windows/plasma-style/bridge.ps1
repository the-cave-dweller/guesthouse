# The channel carries images, not code or filenames supplied by the theme.
$ErrorActionPreference = 'Stop'
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$control = @'
$ErrorActionPreference = 'Stop'
$action = [Console]::ReadLine()
$prefix = 'Local\Guesthouse.PlasmaStyle.'
$ready = $null
if (![Threading.EventWaitHandle]::TryOpenExisting($prefix+'ready',[ref]$ready)) { 'absent'; return }
if ($action -eq 'restore') {
    $stop = [Threading.EventWaitHandle]::OpenExisting($prefix+'stop')
    [void]$stop.Set()
    if ($ready.WaitOne(3500)) { 'restored' }
    return
}
if ($action -eq 'renew') {
    [void][Threading.EventWaitHandle]::OpenExisting($prefix+'renew').Set()
    'active'
    return
}
$bytes = [Convert]::FromBase64String($action)
if (!$bytes.Length -or $bytes.Length -gt 250000) { return }
$map = [IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting($prefix+'data')
$stream = $map.CreateViewStream()
$writer = New-Object IO.BinaryWriter($stream)
$writer.Write([int]$bytes.Length)
$writer.Write($bytes)
$writer.Dispose()
$ack = [Threading.EventWaitHandle]::OpenExisting($prefix+'painted')
[void]$ack.Reset()
[void][Threading.EventWaitHandle]::OpenExisting($prefix+'paint').Set()
if ($ack.WaitOne(3500)) { 'active' }
'@
function Signal-Preview($action) {
    $arg = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($control))
    $run = Send-SessionWork 'run' 'console' '5500' "-NoProfile -NonInteractive -EncodedCommand $arg" $action 6500
    if ($run.Ran -and $run.Code -eq 0) { return $run.Output.Trim() }
}
if ($op -ne 'start') { Signal-Preview $op; return }
if ((Signal-Preview 'renew') -eq 'absent') {
    $script = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($worker))
    $arg = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($script))
    $run = Send-SessionWork 'start' 'console' 'plasmastyle' "-NoProfile -NonInteractive -Sta -EncodedCommand $arg" '' 6000
    if (!$run.Ran -or $run.Code -lt 1) { return }
}
for ($i=0; $i -lt 4; $i++) {
    $answer = Signal-Preview $payload
    if ($answer -ne 'absent') { $answer; return }
    Start-Sleep -Milliseconds 175
}
