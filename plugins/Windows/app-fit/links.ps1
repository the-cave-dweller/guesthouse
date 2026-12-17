# Resolve the signed-in profile each time. A Known Folder ID is stable
# across languages, OneDrive moves and custom display names.
$shell = New-Object -ComObject Shell.Application
$folders = @{}
$ids = @{
    DESKTOP   = 'B4BFCC3A-DB2C-424C-B029-7FE99A87C641'
    DOCUMENTS = 'FDD39AD0-238F-46AF-ADB4-6C85480369C7'
    DOWNLOAD  = '374DE290-123F-4565-9164-39C4925E467B'
    PICTURES  = '33E28130-4E1E-4676-835A-98395C3BC3BB'
    VIDEOS    = '18989B1D-99B5-455B-841C-AB7C74E4DDFC'
    MUSIC     = '4BD8D571-6D19-48D3-BE97-422220080E43'
}
$fallbacks = @{
    DESKTOP = 'DesktopDirectory'
    DOCUMENTS = 'MyDocuments'
    PICTURES = 'MyPictures'
    VIDEOS = 'MyVideos'
    MUSIC = 'MyMusic'
}
foreach ($kind in $ids.Keys) {
    $item = $null
    try { $item = $shell.Namespace('shell:::{' + $ids[$kind] + '}').Self } catch { $item = $null }
    $place = $item.Path
    if (!$place -or !(Test-Path -LiteralPath $place -PathType Container -ErrorAction SilentlyContinue)) {
        if ($kind -eq 'DOWNLOAD') {
            $place = $shell.Namespace('shell:Downloads').Self.Path
        } else {
            $place = [Environment]::GetFolderPath($fallbacks[$kind])
        }
    }
    if ($place -and $place -ne $env:USERPROFILE -and $place -ne [IO.Path]::GetPathRoot($place)) {
        $folders[$kind] = $place
    }
}
$wsh = New-Object -ComObject WScript.Shell
$marker = 'Guesthouse Plasma folder ' + $data.token
if (!$data.remove) {
    # The WebDAV drive may appear after the interactive desktop.
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        $drives = @(Find-SharedVolume)
        if ($drives.Count -gt 0) { break }
        Start-Sleep -Milliseconds 750
    }
    if ($drives.Count -ne 1) { return }
}
foreach ($kind in $folders.Keys) {
    $folder = $folders[$kind]
    # Never let one redirected role remove another role's shortcut.
    if (@($folders.Values | Where-Object { $_ -eq $folder }).Count -ne 1) { continue }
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
