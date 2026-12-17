# Run with pwsh -NoProfile -File tests/windows/display-label.ps1.
# Compile the actual Configuration Manager declarations but never call them.
# Bind the label script to an in-memory PnP device and registry on any OS.
$ErrorActionPreference = 'Stop'
$source = Get-Content -LiteralPath "$PSScriptRoot/../../linux/app-core/src/actions/display_label.ps1" -Raw
if ($source -notmatch "(?s)Add-Type -TypeDefinition @'\r?\n(?<code>.*?)\r?\n'@") { throw 'Missing device API' }
Add-Type -TypeDefinition $Matches.code
Add-Type -TypeDefinition @'
public class SimulatedDisplay {
    public static string Name;
    public static int Writes;
    public static bool Denied;
    public SimulatedDisplay(string id) {
        if (id != @"ROOT\DISPLAY\0001") throw new System.Exception("Wrong device");
    }
    public string Read() { return Name; }
    public void Write(string name, bool remove) {
        if (Denied) throw new System.Exception("Denied");
        Writes++;
        Name = remove ? null : name;
    }
}
'@
$scriptUnderTest = [scriptblock]::Create($source.Replace('[GpuPvDisplayLabel]::new', '[SimulatedDisplay]::new'))
$store = @{}
$devices = @(
    [pscustomobject]@{ InstanceId = 'PCI\VEN_10DE&DEV_2BFE\123' }
    [pscustomobject]@{ InstanceId = 'ROOT\DISPLAY\0000' }
    [pscustomobject]@{ InstanceId = 'ROOT\DISPLAY\0001' }
)

function Get-PnpDevice {
    param([switch]$PresentOnly, $Class)
    if (-not $PresentOnly -or $Class -ne 'Display') { throw 'Unexpected query' }
    $devices
}
function Get-PnpDeviceProperty {
    param($InstanceId, $KeyName)
    if ($KeyName -ne 'DEVPKEY_Device_HardwareIds') { throw 'Unexpected property' }
    $ours = $InstanceId -eq 'ROOT\DISPLAY\0001'
    [pscustomobject]@{ Data = if ($ours) { 'Root\GuesthouseDisplay' } else { 'Root\Other' } }
}
function Test-Path { param($LiteralPath) $LiteralPath -eq 'HKLM:\SOFTWARE\Guesthouse' }
function New-Item { throw 'Unexpected registry path' }
function Get-ItemProperty { $store }
function New-ItemProperty {
    param($LiteralPath, $Name, $Value, $PropertyType, [switch]$Force)
    if (-not (Test-Path $LiteralPath) -or -not $Force -or $PropertyType -ne 'String') { throw 'Unexpected save' }
    $store[$Name] = $Value
}
function Remove-ItemProperty {
    param($LiteralPath, $Name)
    if (-not (Test-Path $LiteralPath)) { throw 'Unexpected removal' }
    $store.Remove($Name)
}

function Check-Label {
    param([string]$Label, $Expected, [int]$Writes, [int]$Records, [string]$Result)
    $response = & $scriptUnderTest
    if ($response -notlike "$Result*" -or [SimulatedDisplay]::Name -cne $Expected -or
        [SimulatedDisplay]::Writes -ne $Writes -or $store.Count -ne $Records) {
        throw "Unexpected result for label $Label, $response, name '$([SimulatedDisplay]::Name)', $([SimulatedDisplay]::Writes) writes, $($store.Count) records"
    }
}

$first = 'NVIDIA GeForce RTX 5090 (GPU-PV display, host PCI 10DE:2B85)'
$second = 'NVIDIA GeForce RTX 4080 (GPU-PV display, host PCI 10DE:2704)'
Check-Label '' $null 0 0 'kept'
Check-Label $first $first 1 1 'updated'
Check-Label $first $first 1 1 'kept'
Check-Label $second $second 2 1 'updated'
Check-Label '' $null 3 0 'updated'
[SimulatedDisplay]::Name = 'Existing display label'
Check-Label $first $first 4 1 'updated'
Check-Label '' 'Existing display label' 5 0 'updated'
[SimulatedDisplay]::Denied = $true
Check-Label $first 'Existing display label' 5 1 'FAILED'
[SimulatedDisplay]::Denied = $false
Check-Label $first $first 6 1 'updated'
[SimulatedDisplay]::Name = 'Edited after startup'
Check-Label $second 'Edited after startup' 6 1 'kept'
Check-Label '' 'Edited after startup' 6 0 'kept'
Check-Label $first $first 7 1 'updated'
[SimulatedDisplay]::Name = 'Edited after startup'
Check-Label $first 'Edited after startup' 7 1 'kept'
Check-Label '' 'Edited after startup' 7 0 'kept'
$devices += $devices[2]
Check-Label $first 'Edited after startup' 7 0 'FAILED'
$devices = @()
Check-Label $first 'Edited after startup' 7 0 'FAILED'
'16 simulated display label checks passed.'
