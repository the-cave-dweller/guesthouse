# Resolve known folders in the signed-in Windows profile, including relocated ones.
$folders = @{
    DESKTOP = [Environment]::GetFolderPath('DesktopDirectory')
    DOCUMENTS = [Environment]::GetFolderPath('MyDocuments')
    PICTURES = [Environment]::GetFolderPath('MyPictures')
    VIDEOS = [Environment]::GetFolderPath('MyVideos')
    MUSIC = [Environment]::GetFolderPath('MyMusic')
    DOWNLOAD = (New-Object -ComObject Shell.Application).Namespace('shell:Downloads').Self.Path
}
$wsh = New-Object -ComObject WScript.Shell
$marker = 'Guesthouse Plasma folder ' + $data.token
if (!$data.remove) {
    # The WebDAV drive may appear after the interactive desktop.
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        $drives = @(Get-PSDrive -PSProvider FileSystem | Where-Object { $_.DisplayRoot -match '^\\\\10\.0\.2\.4(@80)?\\' })
        if ($drives.Count -gt 0) { break }
        Start-Sleep -Milliseconds 750
    }
    if ($drives.Count -ne 1) { return }
}
foreach ($kind in $folders.Keys) {
    $folder = $folders[$kind]
    if (!$folder -or !(Test-Path -LiteralPath $folder -PathType Container)) { continue }
    $path = Join-Path $folder ("Linux (" + $data.machine + ").lnk")
    $exists = Test-Path -LiteralPath $path
    $lnk = $wsh.CreateShortcut($path)
    # A same-named shortcut may belong to the user or another instance.
    # Require our own marker on both update and removal.
    if ($exists -and $lnk.Description -ne $marker) { continue }
    if ($data.remove -or $kind -notin $data.keys) {
        if ($exists) { Remove-Item -LiteralPath $path }
        continue
    }
    $dest = $drives[0].Root
    if (!$data.direct) { $dest = Join-Path $dest $kind }
    if (!(Test-Path -LiteralPath $dest -PathType Container)) { continue }
    $lnk.TargetPath = $dest
    $lnk.Description = $marker
    $lnk.Save()
}
