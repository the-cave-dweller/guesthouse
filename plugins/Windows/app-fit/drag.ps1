# Only answer for the Explorer window where the physical drag started.
# An unrelated window may have an item with the same name selected.
if ($data.request -notmatch '^[a-f0-9]{32}$' -or $data.window -notmatch '^[0-9]{1,20}$') { return }
$drives = @(Find-SharedVolume)
if ($drives.Count -ne 1) { return }
$root=$drives[0].Root
$note=Join-Path $root ('GH-'+$data.request+'.txt')
$reply=@()
$icon=''
$folder=$false
try {
 # Shell.Windows has one entry per tab, often sharing the root HWND.
 # Use the foreground shell tab or decline an ambiguous selection.
 $shell=New-Object -ComObject Shell.Application
 $views=@($shell.Windows() | Where-Object { $_.FullName -like '*\explorer.exe' -and [string]$_.HWND -eq $data.window })
 if ($views.Count) {
  try {
 Add-Type -AssemblyName System.Drawing
 Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Drawing;
using System.Drawing.Imaging;
public static class ExplorerVisual {
    [ComImport, Guid("6D5140C1-7436-11CE-8034-00AA006009FA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Services {
        [PreserveSig] int QueryService(ref Guid service, ref Guid iid, out IntPtr result);
    }
    [ComImport, Guid("000214E2-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Browser {
        [PreserveSig] int GetWindow(out IntPtr tab);
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    public static bool Active(object tab, long parent) {
        var service = new Guid("4C96BE40-915C-11CF-99D3-00AA004AE837");
        var iid = typeof(Browser).GUID;
        IntPtr ptr;
        if (((Services)tab).QueryService(ref service, ref iid, out ptr) != 0 || ptr == IntPtr.Zero) return false;
        try {
            IntPtr hwnd;
            var browser = (Browser)Marshal.GetObjectForIUnknown(ptr);
            var active = FindWindowEx(new IntPtr(parent), IntPtr.Zero, "ShellTabWindowClass", null);
            return browser.GetWindow(out hwnd) == 0 && hwnd == active && hwnd != IntPtr.Zero;
        } finally { Marshal.Release(ptr); }
    }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Info {
        public IntPtr icon;
        public int index;
        public uint attributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)] public string name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=80)] public string kind;
    }
    [DllImport("shell32.dll", CharSet=CharSet.Unicode)]
    static extern IntPtr SHGetFileInfo(string path, uint attributes, out Info info, uint size, uint flags);
    [DllImport("user32.dll")]
    static extern bool DestroyIcon(IntPtr icon);
    public static string Capture(string path) {
        Info info;
        if (SHGetFileInfo(path, 0, out info, (uint)Marshal.SizeOf(typeof(Info)), 0x100) == IntPtr.Zero
            || info.icon == IntPtr.Zero) return "";
        try {
            using (var icon = Icon.FromHandle(info.icon))
            using (var bitmap = icon.ToBitmap()) {
                int n = bitmap.Width;
                if (n < 12 || n > 96 || n != bitmap.Height) return "";
                var data = bitmap.LockBits(new Rectangle(0,0,n,n), ImageLockMode.ReadOnly, PixelFormat.Format32bppPArgb);
                try {
                    var bytes = new byte[4*n*n];
                    for (int i=0; i<n; i++)
                        Marshal.Copy(IntPtr.Add(data.Scan0, i*data.Stride), bytes, 4*n*i, 4*n);
                    return Convert.ToBase64String(bytes);
                } finally { bitmap.UnlockBits(data); }
            }
        } finally { DestroyIcon(info.icon); }
    }
}
'@ -ReferencedAssemblies System.Drawing
  } catch {}
 }
 if ($views.Count -gt 1) {
  $views=@($views | Where-Object { [ExplorerVisual]::Active($_, [long]$data.window) })
 }
 if($views.Count -eq 1) {
  $items=$views[0].Document.SelectedItems()
  if ($items.Count -gt 0 -and $items.Count -le 128) {
   # The guest can render a special folder even if it cannot be exported.
   # Never include a guest-only path in the reply.
   $item=$items.Item(0)
   $first=$item.Path
   # Home also exposes virtual shell folders. Exclude browsable archive
   # files. This hint never grants access to the selection.
   $folder=[bool]($item.IsFolder -and ((-not $item.IsFileSystem -and $first -like '::*') -or
                  ($first -and [IO.Directory]::Exists($first))))
   if ($first -and $first.Length -le 32767 -and $first -match '^(?:[A-Za-z]:\\|::\{)') {
    try { $icon=[ExplorerVisual]::Capture($first) } catch {}
   }
   foreach ($item in $items) {
    $name=$item.Path
    if (!$name.StartsWith($root,[StringComparison]::OrdinalIgnoreCase)) { $reply=@();break }
    $reply+=$name.Substring($root.Length).Replace('\','/')
   }
  }
 }
} catch { $reply=@() }
[IO.File]::WriteAllText($note,(ConvertTo-Json -InputObject @{paths=$reply;visual=$icon;folder=$folder} -Compress))
