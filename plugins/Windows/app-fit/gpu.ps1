# Only the signed-in user. Keep a receipt so changing this option never
# removes a preference edited by the user or another program afterwards.
$base = [Microsoft.Win32.Registry]::CurrentUser
$ownedPath = 'Software\Guesthouse\Plasma\GPU'
$prefs = $base.CreateSubKey('Software\Microsoft\DirectX\UserGpuPreferences')
if (!$data.enable) {
    $owned = $base.OpenSubKey($ownedPath, $true)
    if ($owned) {
        foreach ($path in $owned.GetValueNames()) {
            $record = ConvertFrom-Json $owned.GetValue($path)
            if ($prefs.GetValue($path) -ceq $record.written) {
                if ($null -eq $record.old) { $prefs.DeleteValue($path, $false) }
                else { $prefs.SetValue($path, [string]$record.old) }
            }
            $owned.DeleteValue($path, $false)
        }
    }
    'gpu ready'
    return
}
$owned = $base.CreateSubKey($ownedPath)
$paths = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
function Include-Program([string]$path) {
    if ($path -match '^[a-z]:\\[^:*?"<>|]+\.exe$' -and $path.Length -le 1024) {
        try {
            $file = [IO.Path]::GetFullPath($path)
            if ([IO.DriveInfo]::new($file.Substring(0,3)).DriveType -eq 'Fixed' -and [IO.File]::Exists($file)) {
                [void]$paths.Add($file)
            }
        } catch { return }
    }
}
foreach ($item in $data.windows) {
    $proc = Get-Process -Id $item.pid -ErrorAction SilentlyContinue
    if ($proc -and $proc.SessionId -eq [Diagnostics.Process]::GetCurrentProcess().SessionId -and
        [IO.Path]::GetFileName($proc.Path) -eq $item.exe) { Include-Program $proc.Path }
}
foreach ($file in $data.programs) { Include-Program $file }
if ($data.catalogue) {
    # Resolve the installed package version, not an alias or a localized label.
    foreach ($package in (Get-AppxPackage -PackageTypeFilter Main -ErrorAction SilentlyContinue)) {
        if (!$package.InstallLocation -or $package.IsFramework) { continue }
        try {
            $manifest = Get-AppxPackageManifest -Package $package.PackageFullName -ErrorAction Stop
            foreach ($entry in $manifest.Package.Applications.Application) {
                if ($entry.Executable -and $entry.VisualElements.AppListEntry -ne 'none' -and
                    $entry.Executable -notmatch '[:$]|\.\.') {
                    Include-Program ([IO.Path]::Combine($package.InstallLocation,$entry.Executable))
                }
            }
        } catch { continue }
    }
}
foreach ($path in $paths) {
    if ($null -ne $owned.GetValue($path)) { continue }
    $old = $prefs.GetValue($path)
    if ($null -ne $old -and ($prefs.GetValueKind($path) -ne 'String' -or
        $old -match '(^|;)\s*GpuPreference\s*=')) { continue }
    $value = [string]$old
    if ($value -and !$value.EndsWith(';')) { $value += ';' }
    $value += 'GpuPreference=2;'
    $owned.SetValue($path, (ConvertTo-Json @{old=$old;written=$value} -Compress))
    $prefs.SetValue($path,$value)
}
'gpu ready'
