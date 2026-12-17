# Redirect the signed-in user's Known Folders without moving any local files.
# The original paths are journaled before changing the shell. Never restore
# over a newer choice made by the user or by a different folder provider.
if ($data.token -notmatch '^[a-f0-9]{20}$' -or $data.request -notmatch '^[a-f0-9]{32}$') { return }
$ids = @{
 DESKTOP='B4BFCC3A-DB2C-424C-B029-7FE99A87C641'
 DOCUMENTS='FDD39AD0-238F-46AF-ADB4-6C85480369C7'
 DOWNLOAD='374DE290-123F-4565-9164-39C4925E467B'
 PICTURES='33E28130-4E1E-4676-835A-98395C3BC3BB'
 VIDEOS='18989B1D-99B5-455B-841C-AB7C74E4DDFC'
 MUSIC='4BD8D571-6D19-48D3-BE97-422220080E43'
}
$drives = @()
for ($n=0; $n -lt 16; $n++) {
 $drives = @(Find-SharedVolume)
 if ($drives.Count -eq 1) { break }
 Start-Sleep -Milliseconds 500
}
if ($drives.Count -ne 1) { return }
$drive = $drives[0].Root
$note = Join-Path $drive ('GH-' + $data.request + '.txt')
$report = @()
try {
 Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Personal {
 [DllImport("shell32.dll", ExactSpelling=true, PreserveSig=false)]
 static extern void SHGetKnownFolderPath(ref Guid id, uint flags, IntPtr token, out IntPtr path);
 [DllImport("shell32.dll", ExactSpelling=true, CharSet=CharSet.Unicode, PreserveSig=false)]
 static extern void SHSetKnownFolderPath(ref Guid id, uint flags, IntPtr token, string path);
 [DllImport("shell32.dll")]
 public static extern void SHChangeNotify(int eventId, uint flags, IntPtr a, IntPtr b);
 // Pass a real null backup path, including under Windows PowerShell 5.
 public static void Save(string file, string json) {
   string tmp = file + ".tmp";
   System.IO.File.WriteAllText(tmp,json);
   if (System.IO.File.Exists(file)) System.IO.File.Replace(tmp,file,null);
   else System.IO.File.Move(tmp,file);
 }
 public static string Get(Guid id) {
   IntPtr path;
   SHGetKnownFolderPath(ref id, 0x4000, IntPtr.Zero, out path);
   try { return Marshal.PtrToStringUni(path); } finally { Marshal.FreeCoTaskMem(path); }
 }
 public static void Set(Guid id, string path) {
   SHSetKnownFolderPath(ref id, 0, IntPtr.Zero, path);
   if (!String.Equals(Get(id),path,StringComparison.OrdinalIgnoreCase))
     throw new InvalidOperationException("Path not applied");
 }
}
'@
 $save = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) ('Guesthouse\PlasmaFolders\'+$data.token)
 [void][IO.Directory]::CreateDirectory($save)
 foreach ($key in $ids.Keys) {
  $journal = Join-Path $save ($key+'.json')
  $id = [Guid]$ids[$key]
  $saved = $null
  try {
   $current = [Personal]::Get($id)
   if (Test-Path -LiteralPath $journal) {
    $saved = [IO.File]::ReadAllText($journal) | ConvertFrom-Json
    if ($current -ne $saved.target -and $current -ne $saved.original -and $current -ne $saved.previous) {
      $report += "$key=changed"; continue
    }
   }
   if ($data.remove -or $key -notin $data.keys) {
    if ($saved) {
     if ($current -eq $saved.target -or $current -eq $saved.previous) { [Personal]::Set($id, $saved.original) }
     [IO.File]::Delete($journal)
    }
    $report += "$key=local"; continue
   }
   $name = $key
   if ($data.names) { $name = [string]$data.names.$key }
   if ($name -cnotmatch '^[\p{L}\p{Nd}][\p{L}\p{M}\p{Nd} _-]{0,63}(?<! )\z') { $report += "$key=invalid"; continue }
   $dest = Join-Path $drive $name
   if (!(Test-Path -LiteralPath $dest -PathType Container)) { $report += "$key=missing"; continue }
   if (!$saved) {
    if ($current -eq $dest -or !$current -or $current -eq $env:USERPROFILE) {
     $report += "$key=unknown"; continue
    }
    $saved = @{original=$current;target=$dest}
   }
   if ($current -ne $dest) {
    # A failed upgrade must leave the previous redirect reversible.
    $saved = @{original=$saved.original;previous=$current;target=$dest}
    [Personal]::Save($journal, ($saved | ConvertTo-Json -Compress))
    [Personal]::Set($id, $dest)
   }
   if ($saved.previous) {
    [Personal]::Save($journal, (@{original=$saved.original;target=$dest} | ConvertTo-Json -Compress))
   }
   # Only retire the marked shortcut from the previous pairing.
   $old = Join-Path $saved.original ('Linux ('+$data.machine+').lnk')
   if (Test-Path -LiteralPath $old) {
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($old)
    if ($link.Description -eq ('Guesthouse Plasma folder '+$data.token)) { [IO.File]::Delete($old) }
   }
   $report += "$key=shared"
  } catch { $report += ($key+'=error'+$_.Exception.HResult) }
 }
 [Personal]::SHChangeNotify(0x08000000,0,[IntPtr]::Zero,[IntPtr]::Zero)
} catch { $report += ('shell=error'+$_.Exception.HResult) }
[IO.File]::WriteAllText($note,($report -join ','))
