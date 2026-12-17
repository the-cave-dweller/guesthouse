# Runs only as the signed-in user. New icon keys live in the loaded user
# hive. No writing existing customization keys or modifying desktop.ini.
$ErrorActionPreference = 'Stop'
$places = @{
    desktop = 'B4BFCC3A-DB2C-424C-B029-7FE99A87C641'
    home = '59031A47-3F72-44A7-89C5-5595FE6B30EE'
    documents = 'D3162B92-9365-467A-956B-92703ACA08AF'
    downloads = '088E3905-0323-4B02-9826-5D99428E115F'
    pictures = '24AD3AD4-A569-4530-98E1-AB02F9417AA8'
    music = '3DFDF296-DBEC-4FB4-81D1-6A3438BCF4DE'
    videos = 'F86FA3AB-70D2-4FC7-9C99-FCBF05467F3A'
    computer = '20D04FE0-3AEA-1069-A2D8-08002B30309D'
    network = 'F02C1A0D-BE21-4350-88B0-7367FC96EF3C'
    settings = '26EE0668-A00A-44D7-9371-BEB064C98683'
    printers = '2227A280-3AEA-1069-A2DE-08002B30309D'
    favorites = '323CA680-C24D-4099-B94D-446DD2D7249E'
    recent = '22877A6D-37A1-461A-91B0-DBDA5AAEBC99'
    fonts = 'BD84B380-8CA2-1069-AB1D-08000948F534'
}
$explorer = 'Software\Microsoft\Windows\CurrentVersion\Explorer'
$created = [Collections.Generic.Stack[string]]::new()
$changes = [Collections.ArrayList]::new()
$files = @{}

function Publish-Icons([string]$path, $entries) {
    $mapped = @{}
    foreach ($name in $entries.Keys) {
        $role = $entries[$name]
        if ($files.ContainsKey($role)) { $mapped[$name] = $files[$role] + ',0' }
    }
    if (!$mapped.Count) { return }
    $old = $cu.OpenSubKey($path)
    if ($old) { $old.Close(); return }
    # Record only keys created by this session, in deepest-first cleanup order.
    $prefix = ''
    foreach ($part in $path.Split('\')) {
        if ($prefix) { $prefix += '\' }
        $prefix += $part
        $check = $cu.OpenSubKey($prefix)
        if ($check) { $check.Close(); continue }
        $made = $cu.CreateSubKey($prefix,
            [Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree,
            [Microsoft.Win32.RegistryOptions]::Volatile)
        $made.Close()
        $created.Push($prefix)
    }
    $key = $cu.OpenSubKey($path,$true)
    try {
        foreach ($name in $mapped.Keys) {
            if ($null -ne $key.GetValue($name, $null)) { continue }
            $value = $mapped[$name]
            [void]$changes.Add(@{ Path = $path; Name = $name; Value = $value })
            $key.SetValue($name, $value, 'String')
        }
    } finally { $key.Close() }
}

function Set-Icons {
    foreach ($role in $places.Keys) {
        Publish-Icons "$explorer\CLSID\{$($places[$role])}\DefaultIcon" @{''=$role}
    }
    # Only theme a stateful bin when both its states have equivalents.
    if ($files.ContainsKey('trash') -and $files.ContainsKey('full')) {
        Publish-Icons "$explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon" @{
            ''='trash'; empty='trash'; full='full'
        }
    }
    Publish-Icons 'Software\Classes\Folder\DefaultIcon' @{''='folder'}
    Publish-Icons 'Software\Classes\Directory\DefaultIcon' @{''='folder'}
    Publish-Icons "$explorer\Shell Icons" @{'3'='folder'; '4'='open'; '8'='disk'; '11'='optical'}
}

function Restore-Icons {
    foreach ($entry in $changes) {
        $key = $null
        try {
            $key = $cu.OpenSubKey($entry.Path, $true)
            if ($key -and $key.GetValue($entry.Name, $null, 'DoNotExpandEnvironmentNames') -ceq $entry.Value) {
                $key.DeleteValue($entry.Name,$false)
            }
        } catch { $script:failed = $true }
        finally { if ($key) { $key.Close() } }
    }
    foreach ($path in $created) {
        try {
            $key = $cu.OpenSubKey($path)
            if (!$key) { continue }
            try { $empty = !$key.ValueCount -and !$key.SubKeyCount }
            finally { $key.Close() }
            if ($empty) { $cu.DeleteSubKey($path,$false) }
        } catch { $script:failed = $true }
    }
}

function Write-Icons($data, $folder) {
    foreach ($role in (@($places.Keys) + @('folder','open','trash','full','disk','optical'))) {
        $value = $data.PSObject.Properties[$role]
        if (!$value -or $value.Value -isnot [string]) { continue }
        $bytes = [Convert]::FromBase64String($value.Value)
        if ($bytes.Length -lt 30 -or $bytes.Length -gt 180000 -or
            [BitConverter]::ToUInt32($bytes,0) -ne 65536) { throw 'Invalid icon' }
        $path = [IO.Path]::Combine($folder, "$role.ico")
        $stream = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
        try {
            $files[$role] = $path
            $stream.Write($bytes,0,$bytes.Length)
        } finally { $stream.Close() }
    }
}

function Notify-Explorer {
    if ($changes.Count) {
        [Guesthouse.PlasmaIconNotice]::SHChangeNotify(0x08000000,0,[IntPtr]::Zero,[IntPtr]::Zero)
    }
}

# A bounded session also cleans up when Linux disappears before it can
# signal stop. Volatile keys expire with the hive after a hard shutdown.
$cu = [Microsoft.Win32.Registry]::CurrentUser
$prefix = 'Local\Guesthouse.PlasmaIcons.'
$stop = [Threading.EventWaitHandle]::new($false, 'ManualReset', $prefix+'stop')
$renew = [Threading.EventWaitHandle]::new($false, 'AutoReset', $prefix+'renew')
$done = [Threading.EventWaitHandle]::new($false, 'ManualReset', $prefix+'done')
$ready = $null
$failed = $false
$folder = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'Guesthouse-PlasmaIcons-' + [Guid]::NewGuid().ToString('N'))
try {
    $data = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::ReadLine())) | ConvertFrom-Json
    Add-Type -Name PlasmaIconNotice -Namespace Guesthouse -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, IntPtr item1, IntPtr item2);
'@
    [void][IO.Directory]::CreateDirectory($folder)
    Write-Icons $data $folder
    if (!$stop.WaitOne(0)) {
        Set-Icons
        Notify-Explorer
        $state = if ($changes.Count) { 'active' } else { 'unchanged' }
        $ready = [Threading.EventWaitHandle]::new($true, 'ManualReset', $prefix+$state)
        while ([Threading.WaitHandle]::WaitAny([Threading.WaitHandle[]]@($stop, $renew), 90000) -eq 1) {}
    }
} finally {
    if ($ready) { $ready.Dispose() }
    Restore-Icons
    Notify-Explorer
    if (!$failed) {
        foreach ($path in $files.Values) { try { [IO.File]::Delete($path) } catch {} }
        try { [IO.Directory]::Delete($folder,$false) } catch {}
        [void]$done.Set()
    }
    $stop.Dispose()
    $renew.Dispose()
    $done.Dispose()
}
