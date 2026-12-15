# User color preferences only. Keep a single original snapshot across updates.
$personal = 'Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$dwm = 'Software\Microsoft\Windows\DWM'
$accent = 'Software\Microsoft\Windows\CurrentVersion\Explorer\Accent'
$backup = 'Software\Guesthouse\Plasma\OriginalColors'
$cu = [Microsoft.Win32.Registry]::CurrentUser
# Requests can overlap across sign-ins. Serialize the backup and restore
# so the previous accent cannot become the new saved original.
$lock = New-Object Threading.Mutex($false, 'Local\GuesthousePlasmaTheme')
if (!$lock.WaitOne(8000)) { return }
try {
    $restore = $data.restore -eq $true
    $saved = $cu.OpenSubKey($backup, $true)
    if ($restore -and !$saved) { return }
    if (!$restore) {
        Add-Type -AssemblyName System.Windows.Forms
        if ([Windows.Forms.SystemInformation]::HighContrast) { return }
        if ($data.light -notin @(0,1) -or $data.rgb -notmatch '^[0-9a-fA-F]{6}$') { return }
        $rgb = [Convert]::ToInt32($data.rgb,16)
        $bgr = (($rgb -band 255) -shl 16) -bor ($rgb -band 65280) -bor ($rgb -shr 16)
        $color = $bgr -bor -16777216
        if (!$saved) { $saved = $cu.CreateSubKey($backup) }
    }
    $light = [int]$data.light
    $items = @(
        @($personal,'AppsUseLightTheme',$light),
        @($personal,'SystemUsesLightTheme',$light),
        @($dwm,'AccentColor',$color),
        @($dwm,'ColorizationColor',($rgb -bor -16777216)),
        @($accent,'AccentColorMenu',$color),
        @($accent,'StartColorMenu',$color)
    )
    foreach ($entry in $items) {
        $key = $cu.CreateSubKey($entry[0])
        $name = $entry[1]
        try {
            $before = $key.GetValue($name, $null)
            if ($null -ne $before -and $key.GetValueKind($name) -ne 'DWord') { continue }
            $original = $saved.GetValue($name, $null)
            if ($restore) {
                if ($null -eq $original) { continue }
                if ($original -eq 'missing') {
                    $key.DeleteValue($name, $false)
                } else {
                    $key.SetValue($name, [int]$original, 'DWord')
                }
            } else {
                if ($null -eq $original) {
                    if ($null -eq $before) { $before = 'missing' }
                    $saved.SetValue($name, [string]$before, 'String')
                    $saved.Flush()
                }
                $key.SetValue($name, [int]$entry[2], 'DWord')
            }
        } finally { $key.Close() }
    }
    $saved.Close()
    if ($restore) { $cu.DeleteSubKey($backup,$false) }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DesktopColors {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr wnd, uint msg, UIntPtr wParam,
        string lParam, uint flags, uint ms, out UIntPtr result);
}
'@
    $result = [UIntPtr]::Zero
    foreach ($area in @('ImmersiveColorSet','WindowsThemeElement')) {
        [void][DesktopColors]::SendMessageTimeout([IntPtr]65535, 26, [UIntPtr]::Zero, $area, 2, 150, [ref]$result)
    }
} finally {
    $lock.ReleaseMutex()
    $lock.Dispose()
}
