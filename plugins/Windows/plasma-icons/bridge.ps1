# Start a named script through the signed-in session broker. All icon data
# travels as input to that script, separate from the fixed command text.
$ErrorActionPreference = 'Stop'
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$signal = @'
$ErrorActionPreference = 'Stop'
$mode = [Console]::ReadLine()
function Open-Signal($name) {
    $handle = $null
    if ([Threading.EventWaitHandle]::TryOpenExisting("Local\Guesthouse.PlasmaIcons.$name", [ref]$handle)) {
        return $handle
    }
}
if ($mode -eq 'restore') {
    $done = Open-Signal done
    $stop = Open-Signal stop
    if (!$stop) { 'absent'; return }
    [void]$stop.Set()
    if ($done -and $done.WaitOne(3000)) { 'restored' }
    return
}
$attempts = if ($mode -eq 'start') { 100 } else { 1 }
for ($i = 0; $i -lt $attempts; $i++) {
    foreach ($state in @('active', 'unchanged')) {
        $ready = Open-Signal $state
        if (!$ready) { continue }
        $renew = Open-Signal renew
        if ($renew -and $renew.Set()) { $state; return }
    }
    if ($mode -eq 'start') { Start-Sleep -Milliseconds 40 }
}
'absent'
'@
function Signal-Worker($action) {
    $arg = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($signal))
    $run = Send-SessionWork 'run' 'console' '5500' "-NoProfile -NonInteractive -EncodedCommand $arg" $action 6500
    if ($run.Ran -and $run.Code -eq 0) { return $run.Output.Trim() }
}
if ($op -eq 'start') {
    $old = Signal-Worker 'restore'
    if ($old -notin @('restored','absent')) { return }
    $code = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($worker))
    $arg = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $run = Send-SessionWork 'start' 'console' 'plasmaicons' "-NoProfile -NonInteractive -EncodedCommand $arg" $icons 8000
    if (!$run.Ran -or $run.Code -lt 1) { return }
}
Signal-Worker $op
