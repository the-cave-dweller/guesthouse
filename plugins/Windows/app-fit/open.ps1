# The host passes data only. A selected document never becomes a command.
if ($data.drop -match '^plasma[0-9a-f]{32}$') {
    if ($data.name -match '[\\/:*?"<>|\x00-\x1f]' -or $data.name -match '^[.]') { return }
    $root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) ('Guesthouse\Dropped\' + $data.drop)
    $file = Join-Path $root $data.name
} else {
    if (!$data.relative -or $data.relative -match '(^|[\\/])\.\.?([\\/]|$)|[:*?"<>|\x00-\x1f]|^[\\/]') { return }
    $drives = @(Get-PSDrive -PSProvider FileSystem | Where-Object { $_.DisplayRoot -match '^\\\\10\.0\.2\.4(@80)?\\' })
    if ($drives.Count -ne 1) { return }
    $file = Join-Path $drives[0].Root $data.relative
}
if (!(Test-Path -LiteralPath $file -PathType Leaf)) { return }
# Check again after resolving the final path. The desktop menu filters
# by MIME type, while Windows chooses an application by file extension.
$ext = [IO.Path]::GetExtension($file).ToLowerInvariant()
$types = @{
    'notepad.exe' = '.txt','.log','.md','.json','.csv'
    'mspaint.exe' = '.png','.jpg','.jpeg','.bmp','.gif','.tif','.tiff'
    'msedge.exe' = '.pdf','.htm','.html','.webp','.png','.jpg','.jpeg','.gif'
    'winword.exe' = '.docx','.doc','.rtf','.odt'
    'excel.exe' = '.xlsx','.xls','.csv','.ods'
    'powerpnt.exe' = '.pptx','.ppt','.odp'
    'acrord32.exe' = @('.pdf')
    'acrobat.exe' = @('.pdf')
    'wmplayer.exe' = '.mp4','.avi','.mp3','.wav'
    'vlc.exe' = '.mp4','.mkv','.avi','.mp3','.wav','.flac','.ogg'
    'photoshop.exe' = '.psd','.png','.jpg','.jpeg','.tif','.tiff'
}
$types['choose.exe'] = @($types.Values | ForEach-Object { $_ })
$exe = [string]$data.app
if (!$types.ContainsKey($exe) -or $ext -notin $types[$exe]) { return }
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
    Start-Process -FilePath $path -ArgumentList ('"' + $file + '"')
} else {
    Start-Process -FilePath (Join-Path ([Environment]::SystemDirectory) 'OpenWith.exe') -ArgumentList ('"' + $file + '"')
}
