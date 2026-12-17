# Exercise the signed-in settings editor in a disposable profile.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../settings.ps1"
$previousProfile = $env:LOCALAPPDATA
$root = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
$env:LOCALAPPDATA = $root
$dir = Join-Path $root 'CD Projekt Red/Cyberpunk 2077'
$file = Join-Path $dir 'UserSettings.json'
$saved = $file + '.rtx-frame-generation.previous'
$base = '{"data":[{"options":[{"name":"FrameGeneration","type":"string_list","value":"DLSS"},{"name":"DLSSFrameGen","value":true},{"name":"DLSS_MultiFrameGeneration","type":"string_list","is_dynamic":true,"value": "x3", "index": 2},{"name":"Other","value":"x3","index":2}]}]}'
$card = 'NVIDIA GeForce RTX 5080'
$running = $false
function Get-CimInstance {
    foreach ($name in $card) {
        [pscustomobject]@{Name=$name;Status='OK';CurrentHorizontalResolution=3840}
    }
}
function Get-Process { if ($running) { 'running' } }
function Expect($op, $result) {
    $actual = Invoke-FrameSetting $op
    if ($actual -notlike "$result*") {throw "Failed $op. Expected $result. Got $actual"}
}
function Verify([string] $path, [string] $expected) {
    if ([IO.File]::ReadAllText($path) -cne $expected) {throw 'Unexpected file change'}
}
try {
    Expect check 'WAIT Launch'
    $null = [IO.Directory]::CreateDirectory($dir)
    [IO.File]::WriteAllText($file, $base, [Text.UTF8Encoding]::new($true))
    foreach ($card in 'NVIDIA GeForce RTX 4090','NVIDIA RTX 5000 Ada Generation','NVIDIA GeForce RTX 5000 Ada','AMD Radeon') {
        Expect apply 'WAIT Select'
    }
    $card = 'NVIDIA GeForce RTX 5080','NVIDIA GeForce RTX 4090'
    Expect apply 'WAIT Select'
    foreach ($card in 'NVIDIA GeForce RTX 5050','NVIDIA GeForce RTX 5070 Ti Laptop GPU','NVIDIA GeForce RTX 5090 D','NVIDIA GeForce RTX 5080') {
        Expect check 'OK RTX'
    }
    $running = $true
    Expect apply 'WAIT Close'
    $running = $false
    Verify $file $base
    Expect apply 'OK Requested'
    Verify $saved $base
    $changed = $base.Replace('"x3", "index": 2','"x6", "index": 5')
    Verify $file $changed
    if ([IO.File]::ReadAllBytes($file)[0] -ne 239) {throw 'Missing BOM'}
    Expect apply 'OK The game already'
    [IO.File]::WriteAllText($file, $base)
    Expect apply 'WAIT A previous'
    Expect restore 'WAIT The multiplier'
    [IO.File]::WriteAllText($file, $changed.Replace('Other','Unrelated'))
    $card = 'NVIDIA GeForce RTX 4090'
    Expect restore 'OK Restored'
    Verify $file ($base.Replace('Other','Unrelated'))
    if (Test-Path $saved) { throw 'Stale backup' }
    $card = 'NVIDIA GeForce RTX 5080'
    foreach ($bad in 'invalid', $base.Replace('DLSSFrameGen','Off'), $base.Replace('"DLSS"','"FSR"'), $base.Replace('"index": 2','"index": 4')) {
        [IO.File]::WriteAllText($file, $bad)
        Expect apply 'WAIT'
        Verify $file $bad
    }
    [IO.File]::WriteAllText($file,$base)
    $single = $base.Replace('"x3", "index": 2','"x2", "index": 0')
    [IO.File]::WriteAllText($file,$single)
    Expect apply 'OK Requested'
    Verify $file $changed
    Expect restore 'OK Restored'
    Verify $file $single
    $stereo = $base.Replace('{"name":"Other"', '{"name":"Odyssey3D_StereoEnabled","value":true},{"name":"Other"')
    [IO.File]::WriteAllText($file, $stereo)
    Expect check 'WAIT Odyssey'
    Expect apply 'WAIT Odyssey'
    Verify $file $stereo
    if (Test-Path $saved) { throw 'Stereo mode produced a backup' }
    [IO.File]::WriteAllText($file, $stereo.Replace('Enabled","value":true', 'Enabled","value":"false"'))
    Expect apply 'WAIT Cannot'
    [IO.File]::WriteAllText($file, $stereo.Replace('Enabled","value":true', 'Enabled","value":false'))
    Expect apply 'OK Requested'
    # Enabling 3D later must leave the player's restore path available.
    [IO.File]::WriteAllText($file, $stereo.Replace('"x3", "index": 2','"x6", "index": 5'))
    Expect restore 'OK Restored'
    Verify $file $stereo
    [IO.File]::WriteAllText($file,$base)
    $lockPath = $file + '.rtx-frame-generation.lock'
    [IO.File]::WriteAllText($lockPath,'locked')
    Expect apply 'WAIT'
    Verify $lockPath 'locked'
    Verify $file $base
    'Settings tests passed.'
} finally {
    $env:LOCALAPPDATA = $previousProfile
    if ([IO.Directory]::Exists($root)) { [IO.Directory]::Delete($root,$true) }
}
