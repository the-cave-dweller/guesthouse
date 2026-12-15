# Only end an interactive application that still owns the selected main window.
$target = Get-Process -Id ([int]$data.pid) -ErrorAction Stop
$session = [Diagnostics.Process]::GetCurrentProcess().SessionId
if (!$session -or $target.SessionId -ne $session -or $target.Id -eq $PID) { return }
if ($data.force -and ($target.ProcessName -in @('System', 'smss', 'csrss', 'wininit', 'winlogon', 'lsass',
    'services', 'svchost', 'dwm', 'explorer', 'sihost', 'ApplicationFrameHost',
    'ShellExperienceHost', 'StartMenuExperienceHost', 'RuntimeBroker', 'conhost', 'LogonUI') -or
    $target.ProcessName -like 'guesthouse*')) { return }
if (($target.ProcessName + '.exe') -ne $data.exe) { return }
# Keep a handle to this process while revalidating the window. Never kill by name or tree.
$null = $target.Handle
$target.Refresh()
if ($target.HasExited -or $target.MainWindowHandle -eq [IntPtr]::Zero) { return }
if ($target.MainWindowHandle.ToInt64().ToString() -notin $data.windows) { return }
if ($data.force -eq $true) {
    $target.Kill()
} else {
    $null = $target.CloseMainWindow()
}
