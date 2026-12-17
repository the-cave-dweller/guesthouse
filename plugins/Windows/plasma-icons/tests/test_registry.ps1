# Exercise the production functions only against an in-memory user hive.
$ErrorActionPreference = 'Stop'
class FakeKey {
    [hashtable]$Values = @{}
    [int]$ValueCount
    [int]$SubKeyCount
    [void] Close() {}
    [object] GetValue([string]$name, $fallback) { return $this.Values[$name] }
    [object] GetValue([string]$name, $fallback, $options) { return $this.GetValue($name,$null) }
    [void] SetValue([string]$name, $value, $kind) {
        $this.Values[$name] = $value
        $this.ValueCount = $this.Values.Count
    }
    [void] DeleteValue([string]$name, [bool]$strict) {
        $this.Values.Remove($name)
        $this.ValueCount = $this.Values.Count
    }
}
class FakeHive {
    [hashtable]$Map = @{}
    [FakeKey] OpenSubKey([string]$path) { return $this.Map[$path] }
    [FakeKey] OpenSubKey([string]$path, [bool]$write) { return $this.Map[$path] }
    [FakeKey] CreateSubKey([string]$path, $permission, $options) {
        if ($options -ne 'Volatile') { throw "Persistent write" }
        if (!$this.Map.ContainsKey($path)) {
            $this.Map[$path] = [FakeKey]::new()
            $parent = $path.Substring(0, [Math]::Max(0, $path.LastIndexOf('\')))
            if ($this.Map.ContainsKey($parent)) { $this.Map[$parent].SubKeyCount++ }
        }
        return $this.Map[$path]
    }
    [void] DeleteSubKey([string]$path,[bool]$strict) {
        if ($this.Map[$path].SubKeyCount -gt 0 -or $this.Map[$path].ValueCount -gt 0) {
            throw "Removing unrelated data"
        }
        $this.Map.Remove($path)
        $parent = $path.Substring(0, [Math]::Max(0, $path.LastIndexOf('\')))
        if ($this.Map.ContainsKey($parent)) { $this.Map[$parent].SubKeyCount-- }
    }
}

$src = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../icons.ps1'))
$bridge = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../bridge.ps1'))
[void][scriptblock]::Create($src)
[void][scriptblock]::Create($bridge)
if ($src.Length -gt 11500) { throw 'Session command too long' }
$unit = [scriptblock]::Create($src.Substring(0,$src.IndexOf('# A bounded session')))
$folder = [IO.Path]::Combine([IO.Path]::GetTempPath(), [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($folder)
try {
    . $unit
    $cu = [FakeHive]::new()
    $icon = [byte[]]::new(32)
    $icon[2] = 1
    $data = [Convert]::ToBase64String($icon)
    Write-Icons ([PSCustomObject]@{folder=$data; documents=$data; trash=$data; '../foo'=$data}) $folder
    if ($files.Count -ne 3) { throw 'Unknown or missing icon' }
    Set-Icons
    if ($changes.Count -ne 4) { throw "Unexpected activity on an incomplete theme: $($changes.Count)" }
    if ($cu.Map.ContainsKey("$explorer\CLSID\{$($places.pictures)}\DefaultIcon")) { throw 'Unmatched place changed' }
    if ($cu.Map.ContainsKey("$explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon")) {
        throw 'Only one recycle bin state present'
    }
    Restore-Icons
    if ($failed -or $cu.Map.Count) { throw 'Keys left after restoration' }

    . $unit
    $custom = 'Software\Classes\Folder\DefaultIcon'
    $path = "$explorer\CLSID\{$($places.pictures)}\DefaultIcon"
    $cu.CreateSubKey($custom,$null,'Volatile').SetValue('','user.ico','String')
    foreach ($role in @($places.Keys)+@('open','folder','optical','trash','full','disk')) {
        $files[$role] = "$role.ico"
    }
    Set-Icons
    if ($cu.OpenSubKey($custom).GetValue('',$null) -ne 'user.ico') { throw 'Replaced user icon' }
    if ($cu.OpenSubKey($path).GetValue('',$null) -ne 'pictures.ico,0') { throw 'Incorrect place' }
    $cu.OpenSubKey($path).SetValue('','later.ico','String')
    Restore-Icons
    if ($failed -or $cu.OpenSubKey($path).GetValue('',$null) -ne 'later.ico') {
        throw 'Lost a concurrent change'
    }
    if ($cu.OpenSubKey($custom).GetValue('',$null) -ne 'user.ico') { throw 'Lost user icon' }
    Restore-Icons
    if ($failed) { throw 'Restore is not idempotent' }
    'Registry simulation passed'
} finally {
    foreach ($item in [IO.Directory]::GetFiles($folder)) { [IO.File]::Delete($item) }
    [IO.Directory]::Delete($folder)
}
