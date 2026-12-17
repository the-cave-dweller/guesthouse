# The host passes data only. A selected document never becomes a command.
$launch = $data.launch -is [bool] -and $data.launch
if (!$launch) {
    if ($data.drop -match '^plasma[0-9a-f]{32}$') {
        if ($data.name -match '[\\/:*?"<>|\x00-\x1f]' -or $data.name -match '^[.]') { return }
        $root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) ('Guesthouse\Dropped\' + $data.drop)
        $file = Join-Path $root $data.name
    } else {
        if (!$data.relative -or $data.relative -match '(^|[\\/])\.\.?([\\/]|$)|[:*?"<>|\x00-\x1f]|^[\\/]') { return }
        $drives = @(Find-SharedVolume)
        if ($drives.Count -ne 1) { throw 'Cannot identify the active shared drive' }
        $root = $drives[0].Root
        if ($data.large) {
            $token = $data.large
            if ($token -isnot [string]) { throw 'Invalid drive identifier' }
            # include-drive
            if (!$owned -or $saved.share -cne (Share-Tag $drives[0]) -or $data.relative -notmatch '^[\p{L}\p{Nd}][\p{L}\p{M}\p{Nd} _-]{0,63}(?<! )\\') {
                throw 'The read-only Linux folders drive is unavailable.'
            }
            $root = $saved.drive + '\'
        }
        $file = Join-Path $root $data.relative
    }
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw 'File unavailable' }
    # Check again after resolving the final path. The desktop menu filters
    # by MIME type, while Windows chooses an application by file extension.
    $ext = [IO.Path]::GetExtension($file).ToLowerInvariant()
    if ($data.run -eq $true) {
        if ($data.app -ne 'run.exe' -or $ext -ne '.exe') { throw 'Expected a Windows program' }
        # The selected path is data. No shell command, arguments or elevation.
        Start-Process -FilePath $file -WorkingDirectory ([IO.Path]::GetDirectoryName($file))
        return
    }
}
$media = '.mp4','.mkv','.avi','.mp3','.wav','.flac','.ogg','.webm','.mov','.m4v','.mpg','.mpeg','.wmv','.ogv','.m4a','.aac','.opus','.oga','.wma'
$types = @{
    'photos.exe' = '.png','.jpg','.jpeg','.bmp','.gif','.tif','.tiff','.webp','.avif','.heic','.heif','.ico','.jfif','.jpe','.jxl'
    'snippingtool.exe' = '.png','.jpg','.jpeg','.bmp','.gif','.tif','.tiff','.ico','.jfif','.jpe'
    'mediaplayer.exe' = $media
    'notepad.exe' = '.txt','.ini','.log','.md','.json','.csv'
    'mspaint.exe' = '.png','.jpg','.jpeg','.bmp','.gif','.tif','.tiff'
    'msedge.exe' = '.pdf','.htm','.html','.webp','.png','.jpg','.jpeg','.gif'
    'winword.exe' = '.docx','.doc','.rtf','.odt'
    'excel.exe' = '.xlsx','.xls','.csv','.ods'
    'powerpnt.exe' = '.pptx','.ppt','.odp'
    'acrord32.exe' = @('.pdf')
    'acrobat.exe' = @('.pdf')
    'wmplayer.exe' = '.mp4','.avi','.mp3','.wav'
    'vlc.exe' = $media
    'photoshop.exe' = '.psd','.png','.jpg','.jpeg','.tif','.tiff'
}
$types['choose.exe'] = @($types.Values | ForEach-Object { $_ })
$exe = [string]$data.app
if (!$types.ContainsKey($exe) -or ($launch -and $exe -eq 'choose.exe') -or
    (!$launch -and $ext -notin $types[$exe])) { throw 'Unsupported association' }
if ($exe -in 'mediaplayer.exe','photos.exe','snippingtool.exe') {
    # include-player
    return
}
if ($exe -eq 'choose.exe') {
    Start-Process -FilePath (Join-Path ([Environment]::SystemDirectory) 'OpenWith.exe') -ArgumentList ('"' + $file + '"')
    return
}
$path = Join-Path ([Environment]::SystemDirectory) $exe
if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
    $path = $null
    foreach ($parent in @('HKCU:','HKLM:','HKLM:\SOFTWARE\WOW6432Node')) {
        $key = if ($parent -like '*WOW6432Node') { $parent } else { "$parent\Software" }
        $key += "\Microsoft\Windows\CurrentVersion\App Paths\$exe"
        if (Test-Path -LiteralPath $key) {
            $path = (Get-Item -LiteralPath $key).GetValue('').Trim('"')
            if ($path) { break }
        }
    }
    if (!$path -and $exe -eq 'msedge.exe') {
        $path = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft\Edge\Application\msedge.exe'
    }
    if (!$path -and $exe -eq 'wmplayer.exe') {
        $path = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Windows Media Player\wmplayer.exe'
    }
    if (!$path -and $exe -eq 'mspaint.exe') { $path = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\mspaint.exe' }
}
if ($path -and [IO.Path]::GetFileName($path) -eq $exe -and (Test-Path -LiteralPath $path -PathType Leaf)) {
    if ($launch) { Start-Process -FilePath $path }
    else { Start-Process -FilePath $path -ArgumentList ('"' + $file + '"') }
} elseif ($launch) {
    throw 'The selected application is unavailable.'
} else {
    Start-Process -FilePath (Join-Path ([Environment]::SystemDirectory) 'OpenWith.exe') -ArgumentList ('"' + $file + '"')
}
