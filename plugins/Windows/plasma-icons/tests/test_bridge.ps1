# Test the bridge without contacting a session, creating events or reading a hive.
$ErrorActionPreference = 'Stop'
$src = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../icons.ps1'))
$file = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../bridge.ps1'))
$script = [scriptblock]::Create(($file -replace '(?m)^\. \(Join-Path .*$', ''))
$script:worker = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($src))
$icons = 'AAAA'
$events = [Collections.ArrayList]::new()
function Send-SessionWork($verb, $target, $middle, $arguments, $text, $within) {
    if ($target -ne 'console' -or $arguments.Length -gt 32700) { throw 'Bad target or oversized command' }
    $encoded = ($arguments -split ' ')[-1]
    $command = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($encoded))
    [void][scriptblock]::Create($command)
    if ($verb -eq 'start') {
        if ($middle -ne 'plasmaicons' -or $text -cne $icons -or $command -cne $src) {
            throw 'Invalid worker request'
        }
        [void]$events.Add('worker')
        return @{Ran=$true;Code=1234}
    }
    [void]$events.Add($text)
    if ($text -eq 'restore') { return @{Ran=$true;Code=0;Output="restored`n"} }
    return @{Ran=$true;Code=0;Output="active`n"}
}
foreach ($op in @('start','renew','restore')) {
    $state = & $script
    if ($op -eq 'restore') {
        if ($state -ne 'restored') { throw 'Missing stop acknowledgement' }
    } elseif ($state -ne 'active') { throw 'No worker' }
}
if (($events -join ',') -ne 'restore,worker,start,renew,restore') { throw 'Incorrect session lifecycle' }
'Session simulation passed'
