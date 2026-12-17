# Register choices for this signed-in user. Only Windows can change UserChoice.
$token = [string]$data.token
if ($token -cnotmatch '^[a-f0-9]{20}$') { throw 'Bad profile ID' }
$id = "GH.Plasma.$token"
$base = "Software\Guesthouse\Plasma\$token"
$dir = Join-Path $env:LOCALAPPDATA "Guesthouse\Plasma\$token"
$exe = Join-Path $dir 'OpenInPlasma.exe'
$cfg = Join-Path $dir 'channel.txt'
$user = [Microsoft.Win32.Registry]::CurrentUser
$registered = 'Software\RegisteredApplications'
# Process the union, so removing an association also removes its old ProgID.
$types = @()
if ($data.apps) { $types += $data.apps.PSObject.Properties.Name }
foreach ($group in 'URLAssociations','FileAssociations') {
    $old = $user.OpenSubKey("$base\Capabilities\$group")
    if ($old) { try { $types += $old.GetValueNames() } finally { $old.Close() } }
}
$types = $types | Sort-Object -Unique
function ReadValue($key, $name) {
    $k = $user.OpenSubKey($key)
    if ($k) { try { return $k.GetValue($name, '') } finally { $k.Close() } }
    return $null
}
function Put($key, $name, $value) {
    $k = $user.CreateSubKey($key)
    try { $k.SetValue($name, [string]$value, [Microsoft.Win32.RegistryValueKind]::String) }
    finally { $k.Close() }
}
function Forget($key, $name) {
    $k = $user.OpenSubKey($key, $true)
    if ($k) { try { $k.DeleteValue($name, $false) } finally { $k.Close() } }
}
$owner = (ReadValue $base 'Owner')
if ($null -ne $owner -and $owner -ne $id) { throw 'Profile in use' }
$previous = ReadValue $registered $id
if ($previous -and $previous -ne "$base\Capabilities") { throw 'Name in use' }
$es = (Get-UICulture).TwoLetterISOLanguageName -eq 'es'
$more = if ($es) { 'Explorar más en Linux…' } else { 'Explore more in Linux…' }
if (!$data.remove) {
    if ($data.channel -cnotmatch '^GH-Plasma-[a-f0-9]{32}$') { throw 'Bad channel' }
    $drive = Get-PSDrive -PSProvider FileSystem | Where-Object {
        $_.DisplayRoot -match '^\\\\10\.0\.2\.4(@80)?\\' -and
        (Test-Path -LiteralPath (Join-Path $_.Root $data.channel) -PathType Container)
    } | Select-Object -First 1
    if (!$drive) { throw 'Connect the Guesthouse share first' }
    if (!$owner -and (Test-Path -LiteralPath $dir)) { throw 'Profile folder in use' }
    Put $base Owner $id
    [void][IO.Directory]::CreateDirectory($dir)
    # A small windowless file association helper receives one literal argument.
    # No resident service, command window or executable on the shared drive.
    $source = [string]$data.source
    $hash = [Convert]::ToBase64String([Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($source)))
    $upgrade = (ReadValue $base 'Version') -ne $hash -or ![IO.File]::Exists($exe)
    if ($upgrade) {
        $tmp = Join-Path $dir ([guid]::NewGuid().ToString('N') + '.exe')
        try {
            Add-Type -TypeDefinition $source -ReferencedAssemblies System.Windows.Forms -OutputType WindowsApplication -OutputAssembly $tmp
            Move-Item -LiteralPath $tmp -Destination $exe -Force
            Put $base Version $hash
        } finally { [IO.File]::Delete($tmp) }
    }
    [IO.File]::WriteAllText($cfg, (Join-Path $drive.Root $data.channel))
} elseif (!$owner) {
    'defaults ready'
    return
}
foreach ($type in $types) {
    if ($type -cnotmatch '^(https?|mailto|\.[a-z0-9]{1,6})$') { throw 'Bad association' }
    $prog = "$id." + $type.TrimStart('.')
    $file = $type.StartsWith('.')
    $key = "Software\Classes\$prog"
    $assoc = if ($file) { 'FileAssociations' } else { 'URLAssociations' }
    $with = "Software\Classes\$type\OpenWithProgids"
    $existing = ReadValue $key 'Owner'
    if ($null -ne $existing -and $existing -ne $id) { throw 'Association in use' }
    $entry = $data.apps.$type
    $picker = $file -and $entry -is [array]
    $label = if ($picker) { ($entry -join ', ') } else { [string]$entry }
    $browse = $file -and $data.browse -and $label -and !$data.remove
    if ($file) {
        # A profile-owned verb also works when Explorer groups Open With
        # entries by executable. Do not replace any built-in shell commands.
        $verb = "Software\Classes\SystemFileAssociations\$type\shell\$id"
        if ((Test-Path -LiteralPath "HKCU:\$verb") -and (ReadValue $verb 'Owner') -ne $id) {
            throw 'Verb in use'
        }
        if ($browse) {
            Put $verb Owner $id
            Put $verb MUIVerb $more
            Put $verb MultiSelectModel 'Single'
            Put "$verb\command" '' ('"' + $exe + '" --browse "%1"')
        } elseif ((ReadValue $verb 'Owner') -eq $id) {
            $user.DeleteSubKeyTree($verb, $false)
        }
    }
    if ($data.remove -or !$label -or ($picker -and !$browse)) {
        if ($file) { Forget $with $prog }
        Forget "$base\Capabilities\$assoc" $type
        $user.DeleteSubKeyTree($key, $false)
        continue
    }
    $name = if ($file -and $data.choices -and $browse) {
        if ($picker) { $more } elseif ($es) { 'Plasma (predeterminada)' } else { 'Plasma (default)' }
    } elseif ($picker) { "$more (Plasma)" } else { "$label (Plasma)" }
    $argsForFile = if ($picker) { ' --browse "%1"' } else { ' "%1"' }
    Put $key Owner $id
    Put $key '' $name
    Put "$key\Application" ApplicationName $name
    Put "$key\Application" ApplicationDescription $name
    Put "$key\shell\open\command" '' ('"' + $exe + '"' + $argsForFile)
    if (!$file) { Put $key 'URL Protocol' '' }
    elseif ($data.choices -and $browse) { Forget $with $prog; Put $key NoOpenWith '' }
    else { Forget $key NoOpenWith; Put $with $prog '' }
    Put "$base\Capabilities\$assoc" $type $prog
}
# Explorer groups commands by executable. Keep a separate identity per
# Linux desktop entry, across all of its extensions and label changes.
$pool = "$base\Programs"
$apps = @{}
if ($data.browse -and !$data.remove -and $data.choices) {
    foreach ($row in $data.choices.PSObject.Properties) {
        if ($row.Name -cnotmatch '^[a-f0-9]{20}$') { throw 'Bad desktop ID' }
        $apps[$row.Name] = $row.Value
    }
    $apps['more'] = @($more, @($types | Where-Object { $_.StartsWith('.') -and $data.apps.$_ }))
}
$old = $user.OpenSubKey($pool)
$ids = @($apps.Keys)
if ($old) { try { $ids += $old.GetSubKeyNames() } finally { $old.Close() } }
foreach ($tag in ($ids | Sort-Object -Unique)) {
    if ($tag -cnotmatch '^([a-f0-9]{20}|more)$') { continue }
    $prog = "$id.$tag"
    $key = "Software\Classes\$prog"
    $cap = "$pool\$tag"
    $binary = Join-Path $dir "$prog.exe"
    $entry = $apps[$tag]
    $name = ReadValue $registered $prog
    if ($name -and $name -ne $cap) { throw 'Name in use' }
    if ((Test-Path -LiteralPath "HKCU:\$key") -and (ReadValue $key 'Owner') -ne $id) { throw 'Program in use' }
    $assoc = "$cap\FileAssociations"
    $old = $user.OpenSubKey($assoc)
    if ($old) {
        try { $prior = $old.GetValueNames() } finally { $old.Close() }
        foreach ($ext in $prior) {
            if ($ext -cnotmatch '^\.[a-z0-9]{1,6}$') { continue }
            if (!$entry -or $ext -notin $entry[1]) {
                Forget "Software\Classes\$ext\OpenWithProgids" $prog
                Forget $assoc $ext
            }
        }
    }
    if (!$entry) {
        if ($name) { Forget $registered $prog }
        if ((ReadValue $key 'Owner') -eq $id) {
            $user.DeleteSubKeyTree($key, $false)
            [IO.File]::Delete($binary)
        }
        $user.DeleteSubKeyTree($cap, $false)
        continue
    }
    Put $key Owner $id
    if ($upgrade -or (ReadValue $cap 'Version') -ne $hash -or ![IO.File]::Exists($binary)) {
        [IO.File]::Copy($exe, $binary, $true)
        Put $cap Version $hash
    }
    # Explorer sorts these captions before its separate Store/chooser group.
    $label = if ($tag -eq 'more') { "🔍 $more" } else { "$($entry[0]) (Linux)" }
    $arg = if ($tag -eq 'more') { '--browse' } else { "--app $tag" }
    Put $key '' $label
    Put "$key\Application" ApplicationName $label
    Put "$key\Application" ApplicationDescription $label
    Put "$key\shell\open\command" '' ('"' + $binary + '" ' + $arg + ' "%1"')
    Put $cap ApplicationName $label
    Put $cap ApplicationDescription $label
    Put $cap ApplicationIcon "$env:SystemRoot\System32\shell32.dll,15"
    foreach ($ext in $entry[1]) {
        if ($ext -cnotmatch '^\.[a-z0-9]{1,6}$' -or !$data.apps.$ext) { throw 'Bad extension' }
        Put $assoc $ext $prog
        Put "Software\Classes\$ext\OpenWithProgids" $prog ''
    }
    if ($tag -ne 'more') { Put $registered $prog $cap }
}
# Only show host-side transfers on the paired drive. The helper and
# the receiving desktop both verify the path again after selection.
foreach ($op in 'copy','move') {
    $verb = "Software\Classes\*\shell\$id.$op"
    if ((ReadValue $verb Owner) -eq $id) { $user.DeleteSubKeyTree($verb,$false) }
    if ($data.remove -or !$data.browse) { continue }
    if ($user.OpenSubKey($verb)) { throw 'Verb in use' }
    $name = if ($op -eq 'copy') {
        if ($es) { 'Copiar a carpeta de Linux…' } else { 'Copy to Linux folder…' }
    } else {
        if ($es) { 'Mover a carpeta de Linux…' } else { 'Move to Linux folder…' }
    }
    Put $verb Owner $id
    Put $verb MUIVerb $name
    Put $verb MultiSelectModel 'Single'
    Put $verb AppliesTo ('System.ItemPathDisplay:~<"' + $drive.Root + '"')
    Put "$verb\command" '' ('"' + $exe + '" --' + $op + ' "%1"')
}
if ($data.remove) {
    if ((ReadValue $registered $id) -eq "$base\Capabilities") { Forget $registered $id }
    [IO.File]::Delete((Join-Path $dir 'stream.txt'))
    [IO.File]::Delete($cfg)
    [IO.File]::Delete($exe)
    if ([IO.Directory]::Exists($dir) -and ![IO.Directory]::GetFileSystemEntries($dir).Length) {
        [IO.Directory]::Delete($dir)
    }
    $user.DeleteSubKeyTree($base, $false)
} else {
    Put "$base\Capabilities" ApplicationName 'Plasma'
    Put "$base\Capabilities" ApplicationDescription 'Open links and shared files with the default apps on the Plasma desktop.'
    Put "$base\Capabilities" ApplicationIcon "$env:SystemRoot\System32\shell32.dll,15"
    Put $registered $id "$base\Capabilities"
    if ($data.choose) { Start-Process "ms-settings:defaultapps?registeredAppUser=$id" }
}
Add-Type -Namespace Guesthouse -Name FileTypes -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int change, uint flags, IntPtr first, IntPtr second);
'@
[Guesthouse.FileTypes]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
'defaults ready'
