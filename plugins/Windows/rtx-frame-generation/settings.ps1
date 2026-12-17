# Runs in the interactive Windows account. Keep all file operations local to
# this account, including on installations with more than one user.
$ErrorActionPreference = 'Stop'

function Read-FrameOptions([string] $text) {
    $settings = $text | ConvertFrom-Json
    if (-not $settings.data) { throw 'schema' }
    # The SDK is loaded even in 2D. Only the saved stereo setting indicates
    # whether the player chose the game's mutually exclusive Odyssey mode.
    # Older game builds may omit the option altogether.
    $stereo = $false
    if ($text -match '"Odyssey3D_StereoEnabled"') {
        $entries = [regex]::Matches($text, '(?s)\{[^{}]*"name"\s*:\s*"Odyssey3D_StereoEnabled"[^{}]*\}')
        if ($entries.Count -ne 1) { throw 'ambiguous stereo mode' }
        $stereo = ($entries[0].Value | ConvertFrom-Json).value
        if ($stereo -isnot [bool]) { throw 'unknown stereo mode' }
    }
    $options = @{}
    foreach ($key in 'FrameGeneration', 'DLSSFrameGen', 'DLSS_MultiFrameGeneration') {
        # An unfamiliar shape is safer to skip than to rewrite. Cyberpunk
        # stores each of these settings as a flat object in the options list.
        $pattern = '(?s)\{[^{}]*"name"\s*:\s*"' + $key + '"[^{}]*\}'
        $found = [regex]::Matches($text, $pattern)
        if ($found.Count -ne 1) { throw 'ambiguous' }
        $chunk = $found[0].Value
        $options[$key] = $chunk | ConvertFrom-Json
        if ($options[$key].name -cne $key) { throw 'schema' }
    }
    $m = $options.DLSS_MultiFrameGeneration
    # When the previous adapter offered only x2, the game saved it at
    # index zero. Preserve that exact pair across an adapter change.
    $single = $m.value -ceq 'x2' -and $m.index -eq 0
    if ($m.type -cne 'string_list' -or $m.is_dynamic -isnot [bool] -or !$m.is_dynamic -or
        $m.value -cnotmatch '^x[2-6]$' -or (!$single -and $m.index -ne ([int]$m.value.Substring(1) - 1)) -or
        [regex]::Matches($chunk, '"value"\s*:\s*"x[2-6]"').Count -ne 1 -or
        [regex]::Matches($chunk, '"index"\s*:\s*[0-5](?=\s*[,}])').Count -ne 1) { throw 'unknown multiplier' }
    $enabled = ($options.FrameGeneration.value -ceq 'DLSS' -and
        $options.DLSSFrameGen.value -is [bool] -and $options.DLSSFrameGen.value)
    return @{ Range = $found[0]; Value = $m.value; Index = $m.index; Enabled = $enabled; Stereo = $stereo }
}

function Test-FrameAdapter {
    # A virtual display can be active beside the GPU-PV adapter. Reject
    # ambiguous NVIDIA selections and workstation cards with similar names.
    $cards = @(Get-CimInstance Win32_VideoController | Where-Object {
        $_.Status -eq 'OK' -and $_.CurrentHorizontalResolution -gt 0 -and $_.Name -match '^NVIDIA '
    })
    return ($cards.Count -eq 1 -and
        $cards[0].Name -match '^NVIDIA GeForce RTX 50[1-9][0-9](?: (?:Ti|SUPER|D|V2|Laptop|GPU))*$')
}

function Invoke-FrameSetting([ValidateSet('check', 'apply', 'restore')] [string] $operation) {
    $tmp = $null
    $lock = $null
    try {
        if ($operation -ne 'restore' -and !(Test-FrameAdapter)) {
            return 'WAIT Select one active GeForce RTX 50 Series adapter in Windows.'
        }
        $folder = $env:LOCALAPPDATA
        if (!$folder -or ![IO.Path]::IsPathRooted($folder) -or $folder.StartsWith('\\')) {
            return 'WAIT A local Windows profile is required.'
        }
        foreach ($part in '', 'CD Projekt Red', 'Cyberpunk 2077') {
            if ($part) { $folder = Join-Path $folder $part }
            if (![IO.Directory]::Exists($folder)) { return 'WAIT Launch Cyberpunk 2077 and save the graphics settings first.' }
            if ([IO.File]::GetAttributes($folder) -band [IO.FileAttributes]::ReparsePoint) { throw 'redirected' }
        }
        $file = Join-Path $folder 'UserSettings.json'
        $backup = $file + '.rtx-frame-generation.previous'
        if (![IO.File]::Exists($file)) { return 'WAIT Save the graphics settings in Cyberpunk 2077 first.' }
        if ($operation -ne 'check') {
            if (Get-Process Cyberpunk2077 -ErrorAction SilentlyContinue) { return 'WAIT Close Cyberpunk 2077 before changing its settings.' }
            $lock = [IO.File]::Open($file + '.rtx-frame-generation.lock', 'CreateNew', 'Write', 'None')
        }
        foreach ($path in $file, $backup) {
            if (Test-Path -LiteralPath $path) {
                $item = Get-Item -LiteralPath $path -Force
                if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    $item.Length -gt 4194304) { throw 'unexpected settings path' }
            }
        }
        $raw = [IO.File]::ReadAllBytes($file)
        $bom = $raw.Length -ge 3 -and $raw[0] -eq 239 -and $raw[1] -eq 187 -and $raw[2] -eq 191
        $encoding = [Text.UTF8Encoding]::new($bom, $true)
        $offset = $encoding.GetPreamble().Length
        $text = $encoding.GetString($raw, $offset, $raw.Length - $offset)
        $current = Read-FrameOptions $text
        if ($operation -eq 'restore') {
            if (![IO.File]::Exists($backup)) { return 'WAIT No saved multiplier for this account.' }
            if ($current.Value -cne 'x6') { return 'WAIT The multiplier changed in the game. Your current choice was kept.' }
            $previous = Read-FrameOptions ([IO.File]::ReadAllText($backup))
            $wanted = $previous.Value
            if ($wanted -ceq 'x6') { throw 'unexpected backup' }
        } else {
            if ($current.Stereo) { return 'WAIT Odyssey 3D is active. Cyberpunk 2077 cannot use frame generation in this mode. Your 3D settings were kept.' }
            if (!$current.Enabled) { return 'WAIT Enable NVIDIA DLSS Frame Generation in Cyberpunk 2077 first.' }
            if ($operation -eq 'check') { return "OK RTX 50 Series detected. Saved setting is $($current.Value). Verify actual frame generation in the game." }
            if ($current.Value -ceq 'x6') { return 'OK The game already requests x6. No change was made.' }
            if (Test-Path -LiteralPath $backup) { return 'WAIT A previous backup exists. Resolve the changed game settings before applying again.' }
            $wanted = 'x6'
        }

        # Preserve formatting, unrelated settings and later changes on restore.
        $range = $current.Range
        $index = if ($operation -eq 'restore') { $previous.Index } else { 5 }
        $chunk = $range.Value -creplace '("value"\s*:\s*")x[2-6]"', ('$1' + $wanted + '"')
        $chunk = $chunk -creplace '("index"\s*:\s*)[0-5](?=\s*[,}])', ('$' + '{1}' + $index)
        $next = $text.Remove($range.Index, $range.Length).Insert($range.Index, $chunk)
        $proposed = Read-FrameOptions $next
        if ($proposed.Value -cne $wanted -or $proposed.Index -ne $index) { throw 'validation failed' }

        $tmp = $file + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
        [IO.File]::WriteAllText($tmp, $next, $encoding)
        if ((Get-Process Cyberpunk2077 -ErrorAction SilentlyContinue) -or
            ![Linq.Enumerable]::SequenceEqual($raw, [IO.File]::ReadAllBytes($file))) {
            return 'WAIT The game started or the file changed. Please check again.'
        }
        if ($operation -eq 'apply') {
            if (!(Test-FrameAdapter)) { return 'WAIT The active adapter changed.' }
            [IO.File]::Replace($tmp, $file, $backup)
            return 'OK Requested x6. Check the multiplier and performance after starting the game.'
        }
        [IO.File]::Replace($tmp, $file, [NullString]::Value)
        [IO.File]::Delete($backup)
        return "OK Restored the previous multiplier ($wanted)."
    } catch {
        return 'WAIT Cannot safely update these settings. Check the file format, local folder and backup.'
    } finally {
        if ($tmp -and [IO.File]::Exists($tmp)) { [IO.File]::Delete($tmp) }
        if ($lock) { $lock.Dispose(); [IO.File]::Delete($file + '.rtx-frame-generation.lock') }
    }
}
