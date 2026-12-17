# Only offer the installed program for the extension the user just selected.
# Windows stays in charge of the final per-user confirmation.
if ($data.token -cnotmatch '^[a-f0-9]{20}$' -or $data.tag -cnotmatch '^[a-f0-9]{20}$' -or
    $data.ext -cnotmatch '^\.[a-z0-9]{1,6}$') { throw 'Invalid selection' }
$id = "GH.Plasma.$($data.token)"
$prog = "$id.$($data.tag)"
$cap = "Software\Guesthouse\Plasma\$($data.token)\Programs\$($data.tag)"
$cu = [Microsoft.Win32.Registry]::CurrentUser
if ($cu.OpenSubKey("Software\Classes\$prog").GetValue('Owner') -ne $id -or
    $cu.OpenSubKey('Software\RegisteredApplications').GetValue($prog) -ne $cap -or
    $cu.OpenSubKey("$cap\FileAssociations").GetValue($data.ext) -ne $prog) { throw 'Not registered' }
Start-Process "ms-settings:defaultapps?registeredAppUser=$prog"
