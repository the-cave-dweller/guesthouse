# A letter may be reassigned after sign-in. Only probe Guesthouse mappings.
function Find-SharedVolume {
    if ($data.request -and $data.request -cnotmatch '^[a-f0-9]{32}$') { throw 'Invalid share challenge' }
    foreach ($volume in Get-PSDrive -PSProvider FileSystem) {
        if ($volume.DisplayRoot -notmatch '^\\\\10\.0\.2\.4(@80)?\\DavWWWRoot\\[a-f0-9]{24,64}\\?$') { continue }
        if ($data.request) {
            $proof = Join-Path $volume.Root ('GH-' + $data.request + '.txt')
            try {
                if (![IO.File]::Exists($proof) -or [IO.File]::ReadAllText($proof) -cne $data.request) { continue }
            } catch { continue }
        }
        $volume
    }
}
