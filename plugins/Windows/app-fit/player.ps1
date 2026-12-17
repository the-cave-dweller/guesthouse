# Packaged apps can ignore the file when started by their execution alias.
$handlers = @{
    'mediaplayer.exe' = 'Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic'
    'photos.exe' = 'Microsoft.Windows.Photos_8wekyb3d8bbwe!App'
    'snippingtool.exe' = 'Microsoft.ScreenSketch_8wekyb3d8bbwe!App'
}
if ($launch) {
    $shell = New-Object -ComObject Shell.Application
    $shell.ShellExecute(('shell:AppsFolder\' + $handlers[$exe]), '', '', 'open', 1)
    return
}
# Follow the same per-extension ProgID as Explorer. A packaged desktop
# app may register a shell verb without supporting ActivateForFile.
$classes = [Microsoft.Win32.Registry]::ClassesRoot
$with = $classes.OpenSubKey("$ext\OpenWithProgids")
$prog = $null
if ($with) {
    try {
        foreach ($id in $with.GetValueNames()) {
            if ($id -notmatch '^AppX[a-z0-9]+$') { continue }
            $app = $classes.OpenSubKey("$id\Application")
            if (!$app) { continue }
            try { if ($app.GetValue('AppUserModelID') -eq $handlers[$exe]) { $prog = $id; break } }
            finally { $app.Close() }
        }
    } finally { $with.Close() }
}
if (!$prog) { throw 'The package does not handle this file type' }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PackageFile {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Info {
        public uint size, mask;
        public IntPtr window;
        public string verb, file, parameters, directory;
        public int show;
        public IntPtr instance, item;
        public string className;
        public IntPtr key;
        public uint hotkey;
        public IntPtr icon, process;
    }
    [DllImport("shell32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool ShellExecuteEx(ref Info request);
    public static void Open(string progId, string path) {
        // SEE_MASK_CLASSNAME | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI
        Info request = new Info {size=(uint)Marshal.SizeOf(typeof(Info)),
            mask=0x441, file=path, className=progId, show=1};
        if (!ShellExecuteEx(ref request))
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
}
'@
[PackageFile]::Open($prog, $file)
