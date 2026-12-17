# Probe only tray app buttons. On an explicit action, also inspect the
# top-level menus of the identified application in this user session.
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$el = [System.Windows.Automation.AutomationElement]
$scope = [System.Windows.Automation.TreeScope]
$button = New-Object System.Windows.Automation.PropertyCondition($el::AutomationIdProperty,'NotifyItemIcon')
$targets = @{}
$out = [Collections.Generic.List[object]]::new()
# Locate the shell before crossing into UI Automation. Scanning desktop
# children can enter unrelated, slow accessibility providers at every click.
try {
    Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class TrayProbe {
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls,IntPtr title);
    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr window);
    [DllImport("dwmapi.dll")]
    static extern int DwmGetWindowAttribute(IntPtr window,int attribute,out int value,int size);
    public static bool Shown(IntPtr window) {
        int cloaked;
        return IsWindowVisible(window) &&
               (DwmGetWindowAttribute(window,14,out cloaked,sizeof(int))!=0 || cloaked==0);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Identifier { public int size; public IntPtr window; public uint uid; public Guid guid; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    delegate bool Callback(IntPtr window, IntPtr arg);
    [DllImport("shell32.dll")]
    static extern int Shell_NotifyIconGetRect(ref Identifier icon, out Rect rect);
    [DllImport("user32.dll")]
    static extern bool EnumWindows(Callback callback, IntPtr arg);
    [DllImport("user32.dll")]
    static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);

    static Dictionary<int, List<IntPtr>> windows = new Dictionary<int, List<IntPtr>>();
    static bool Add(IntPtr window, IntPtr unused) {
        int pid;
        if (GetWindowThreadProcessId(window, out pid) != 0) {
            if (!windows.ContainsKey(pid)) windows[pid] = new List<IntPtr>();
            windows[pid].Add(window);
        }
        return true;
    }
    static void CollectWindows() {
        EnumWindows(Add, IntPtr.Zero);
        // Many notification icons belong to message-only windows.
        IntPtr next = IntPtr.Zero;
        for (int i = 0; i < 2048; ++i) {
            next = FindWindowEx(new IntPtr(-3), next, null, null);
            if (next == IntPtr.Zero) break;
            Add(next, IntPtr.Zero);
        }
    }
    public static Rect? Locate(int process, uint uid, Guid guid) {
        Identifier icon = new Identifier {size=Marshal.SizeOf(typeof(Identifier)), uid=uid, guid=guid};
        Rect rect;
        if (guid != Guid.Empty) {
            if (Shell_NotifyIconGetRect(ref icon, out rect) == 0) return rect;
        } else {
            if(windows.Count==0) CollectWindows();
            if(!windows.ContainsKey(process)) return null;
            foreach (IntPtr handle in windows[process]) {
                int current;
                GetWindowThreadProcessId(handle, out current);
                if (current != process) continue;
                icon.window = handle;
                if (Shell_NotifyIconGetRect(ref icon, out rect) == 0) return rect;
            }
        }
        return null;
    }
}
"@
    $nativeProbe=$true
} catch { $nativeProbe=$false }
function Shell-Root($cls) {
    if ($nativeProbe) {
        $wnd=[TrayProbe]::FindWindow($cls,[IntPtr]::Zero)
        if ($wnd -eq [IntPtr]::Zero -or ![TrayProbe]::Shown($wnd)) { return }
        try { return $el::FromHandle($wnd) }
        catch [System.Windows.Automation.ElementNotAvailableException] { return }
    }
    $filter=[System.Windows.Automation.PropertyCondition]::new($el::ClassNameProperty,$cls)
    $el::RootElement.FindFirst($scope::Children,$filter)
}
function Read-Buttons {
    foreach ($cls in 'Shell_TrayWnd','NotifyIconOverflowWindow','TopLevelWindowForOverflowXamlIsland') {
        $tray = Shell-Root $cls
        if (!$tray -or $tray.Current.IsOffscreen -or (Get-Process -Id $tray.Current.ProcessId).ProcessName -ne 'explorer') { continue }
        foreach ($item in $tray.FindAll($scope::Descendants,$button)) {
            try {
                $info = $item.Current
                if ($info.IsOffscreen -or !$info.IsEnabled -or $info.ProcessId -ne $tray.Current.ProcessId) { continue }
                # Do not export the rest of a multi-line notification tooltip.
                $name = ($info.Name -split '[\r\n,|:\u2013]')[0].Trim()
                if (!$name -or $name.Length -gt 96 -or $name -match '[@/\\\x00-\x1f]') { continue }
                $id = [string]$info.ProcessId + ':' + ($item.GetRuntimeId() -join '.')
                $action = $null
                $can = $item.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$action)

                $row = @{id=$id; name=$name; invoke=$can}
                @{bounds=$info.BoundingRectangle; row=$row; item=$item; root=$tray; action=$action}
            } catch [System.Windows.Automation.ElementNotAvailableException] { continue }
        }
    }
}
$selection = $null
if ($data.activate -cmatch '^([1-9][0-9]{0,9}):-1\.([0-9]{1,20})$') {
    # Registry-backed icons have an exact per-session process and icon key.
    # Rebuilding the desktop inventory while an app is tracking its menu
    # can block on the very popup we were asked to dismiss.
    $selection = @{owner=[int]$Matches[1]; key=$Matches[2]}
    $buttons = @()
} else {
    $buttons = @(Read-Buttons | Select-Object -First 96)
}
foreach ($b in $buttons) {
    $out.Add($b.row)
    $targets[$b.row.id] = @{source=$b}
}
# Windows 11 does not expose the overflow buttons to accessibility until
# their flyout is opened. Treat saved entries only as candidates. Ask the
# shell for a live icon using its GUID or the current window and UID.
function Add-Overflow {
    $path = 'HKCU:\Control Panel\NotifyIconSettings'
    if (!$nativeProbe -or !(Test-Path -LiteralPath $path)) { return }
    $session = (Get-Process -Id $PID).SessionId
    $running = @{}
    if ($selection) {
        $proc = Get-Process -Id $selection.owner
        if ($proc.SessionId -ne $session) { return }
        $running[$proc.ProcessName] = @($proc.Id)
        $keys = @(Get-Item -LiteralPath (Join-Path $path $selection.key))
    } else {
        foreach ($proc in Get-Process | Where-Object SessionId -eq $session) {
            $running[$proc.ProcessName] += @($proc.Id)
        }
        $keys = Get-ChildItem -LiteralPath $path
    }
    $seen = @{}
    foreach ($key in $keys) {
        if ($out.Count -ge 96) { break }
        try {
            $reg = Get-ItemProperty -LiteralPath $key.PSPath
            if ($key.PSChildName -notmatch '^\d{1,20}$' -or $reg.ExecutablePath -notmatch '\.exe$') { continue }
            $app = [IO.Path]::GetFileNameWithoutExtension($reg.ExecutablePath)
            if (!$running.ContainsKey($app)) { continue }
            $guid = if ($reg.IconGuid) { [guid]$reg.IconGuid } else { [guid]::Empty }
            if ($guid -eq [guid]::Empty -and $null -eq $reg.UID) { continue }
            $uid = [int64]$reg.UID -band 4294967295L
            if ($selection -and $data.menu -and $data.item -ceq 'dismiss') {
                # Cancellation uses the exact owner, HWND, HMENU and icon
                # token below. It does not need a fresh screen rectangle.
                $owner = $selection.owner
            } else {
                $rect = $null
                foreach ($owner in $running[$app]) {
                    $rect = [TrayProbe]::Locate($owner,$uid,$guid)
                    if ($rect -or $guid -ne [guid]::Empty) { break }
                }
                if (!$rect) { continue }
            }
            # A previous version of the same application can leave its own
            # record. Match identity, never location, for de-duplication.
            $identity = if ($guid -eq [guid]::Empty) { "$owner.$uid" } else { "$guid" }
            if ($seen.ContainsKey($identity)) { continue }
            $seen[$identity] = $true
            $name = ($reg.InitialTooltip -split '[\r\n,|:\u2013]| - ')[0].Trim()
            if (!$name -or $name.Length -gt 96 -or $name -match '[@/\\\x00-\x1f]') { $name = $app }
            $row = $null
            # Match an exposed button to its own icon, preserving Invoke.
            # Hidden items can all report the arrow's rectangle.
            foreach ($item in $buttons) {
                if ($item.bounds.Contains(($rect.Left+$rect.Right)/2, ($rect.Top+$rect.Bottom)/2)) {
                    $row = $item.row
                    break
                }
            }
            $handle = [string]$owner + ':-1.' + $key.PSChildName
            if (!$row) {
                $row = @{id=$handle; name=$name; invoke=$true}
                $out.Add($row)
            } else {
                $targets.Remove($row.id)
                $row.id = $handle
                $row.name = $name
            }
            $targets[$handle] = @{owner=$owner; uid=$uid; guid=$guid}
            if ($reg.IconSnapshot -is [byte[]] -and $reg.IconSnapshot.Length -le 8192) {
                $row.png = [Convert]::ToBase64String($reg.IconSnapshot)
            }
        } catch { continue } # Entry or owner vanished while sampling.
    }
}
try { Add-Overflow } catch { } # Preserve exposed buttons on older systems.
# Begin tray actions
if ($data.activate) {
    $handle = [string]$data.activate
    $row = $out | Where-Object { $_.id -ceq $handle -and $_.name -ceq $data.name }
    $target = $targets[$handle]
    if (!$row -or !$target) { 'tray-error:target'; return }
    # Targeted input only. Never move the system cursor or send a key to
    # the desktop. Validate the focused button and Explorer root first.
    Add-Type -ReferencedAssemblies Accessibility @"
using System;
using System.Text;
using Accessibility;
using System.Runtime.InteropServices;
public static class TrayActions {
    [StructLayout(LayoutKind.Sequential)]
    struct Gui { public int size, flags; public IntPtr active, focus, capture, owner, moving, caret; public int x,y,r,b; }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref Gui info);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, int flag);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w,int msg,int key,int arg);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr w,int m,IntPtr a,IntPtr b,int flags,int timeout,out IntPtr result);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out int process);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetMenuString(IntPtr m,int i,StringBuilder text,int n,int flag);
    [DllImport("user32.dll")] public static extern int GetMenuState(IntPtr m,int i,int flag);
    [DllImport("user32.dll")] public static extern int GetMenuItemID(IntPtr m,int i);
    [DllImport("user32.dll")] public static extern IntPtr GetSubMenu(IntPtr m,int i);

    // ContextMenuStrip can expose a pane with no UIA children. Its
    // MSAA client object still provides real menu items and actions.
    [DllImport("oleacc.dll")]
    static extern int AccessibleObjectFromWindow(IntPtr w,int obj,ref Guid iid,
        [MarshalAs(UnmanagedType.Interface)]out IAccessible a);
    public sealed class Choice {
        internal IAccessible item;
        internal object child;
        public string label;
        public int state;
        public int index;
        public bool separator;
        public void Invoke() { item.accDoDefaultAction(child); }
    }
    public static Choice[] Accessible(IntPtr w,int owner,int expected) {
        var list=new System.Collections.Generic.List<Choice>();
        int current;
        GetWindowThreadProcessId(w,out current);
        if(current!=owner) return list.ToArray();
        Guid iid=typeof(IAccessible).GUID;
        IAccessible a;
        if(AccessibleObjectFromWindow(w,-4,ref iid,out a)!=0 || a==null ||
           Convert.ToInt32(a.get_accRole(0))!=11) return list.ToArray();
        int count=a.accChildCount;
        // A native command must never borrow a label at a different index.
        if(expected>=0 && count!=expected) return list.ToArray();
        int n=Math.Min(128,count);
        bool separator=false;
        for(int i=1;i<=n;i++) {
            try {
                // MSAA supports child objects and integer IDs on the parent.
                IAccessible child=null;
                try { child=a.get_accChild(i) as IAccessible; } catch(COMException) {}
                IAccessible item=child??a;
                object key=child==null?i:0;
                int role=Convert.ToInt32(item.get_accRole(key));
                if(role==21) {separator=true;continue;}
                if(role!=12) continue;
                int state=Convert.ToInt32(item.get_accState(key));
                string label=item.get_accName(key);
                if((state&0x18000)==0 && !String.IsNullOrWhiteSpace(label)) {
                    list.Add(new Choice{item=item,child=key,label=label,state=state,index=i,separator=separator});
                    separator=false;
                }
            } catch(COMException) {} // A disappearing row needn't hide its siblings.
        }
        return list.ToArray();
    }
    // Query Win32 menus without entering unrelated UI Automation providers.
    delegate bool WindowProc(IntPtr window, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumWindows(WindowProc callback, IntPtr arg);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll",EntryPoint="GetWindowLongW")]
    static extern uint WindowStyle(IntPtr hwnd,int field);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    static extern int GetClassName(IntPtr w,StringBuilder text,int size);
    static bool MayBeMenu(IntPtr w,string cls) {
        if(cls.StartsWith("WindowsForms10.Window.20808.") || cls.EndsWith("QWindowPopup")) return true;
        uint style=WindowStyle(w,-16);
        return (style&0x80000000u)!=0 && (style&0x00C00000u)!=0x00C00000u;
    }
    public static IntPtr[] Popups(int owner,bool native) {
        var result=new System.Collections.Generic.List<IntPtr>();
        var cls=new StringBuilder(128);
        EnumWindows(delegate(IntPtr window,IntPtr arg) {
            int pid;
            GetWindowThreadProcessId(window,out pid);
            if(pid==owner && IsWindowVisible(window) &&
               GetClassName(window,cls,128)>0 && (cls.ToString()=="#32768")==native &&
               (native || MayBeMenu(window,cls.ToString())))
                result.Add(window);
            return true;
        },IntPtr.Zero);
        return result.ToArray();
    }
    public static bool Context(IntPtr root) {
        Gui info=new Gui(); info.size=Marshal.SizeOf(typeof(Gui));
        if(!GetGUIThreadInfo(0,ref info) || info.focus==IntPtr.Zero ||
           GetAncestor(info.focus,2)!=root) return false;
        return PostMessage(info.focus,0x100,0x5D,1) &&
               PostMessage(info.focus,0x101,0x5D,unchecked((int)0xC0000001));
    }
    public static void DismissFlyout(IntPtr root,int pid) {
        int current;
        uint thread=GetWindowThreadProcessId(root,out current);
        if(thread==0 || current!=pid) return;
        Gui info=new Gui(); info.size=Marshal.SizeOf(typeof(Gui));
        if(!GetGUIThreadInfo(thread,ref info) || info.focus==IntPtr.Zero ||
           GetAncestor(info.focus,2)!=root) return;
        PostMessage(info.focus,0x100,27,1);
        PostMessage(info.focus,0x101,27,unchecked((int)0xC0000001));
    }
    public static IntPtr NativeMenu(IntPtr w,int owner) {
        int current; IntPtr menu;
        GetWindowThreadProcessId(w,out current);
        if (owner!=current || SendMessageTimeout(w,0x1E1,IntPtr.Zero,IntPtr.Zero,2,80,out menu)==IntPtr.Zero)
            return IntPtr.Zero;
        return menu;
    }
    public static string Label(IntPtr m, int i) {
        var text=new StringBuilder(320);
        GetMenuString(m,i,text,320,0x400);
        return text.ToString();
    }
    public static bool Cancel(IntPtr w,int owner) {
        int current;
        uint thread=GetWindowThreadProcessId(w,out current);
        if(current!=owner) return false;
        Gui info=new Gui(); info.size=Marshal.SizeOf(typeof(Gui));
        if(GetGUIThreadInfo(thread,ref info) && info.owner!=IntPtr.Zero) {
            if(GetWindowThreadProcessId(info.owner,out current)!=thread || current!=owner) return false;
            IntPtr result;
            return SendMessageTimeout(info.owner,0x1F,IntPtr.Zero,IntPtr.Zero,2,80,out result)!=IntPtr.Zero;
        }
        return PostMessage(w,0x100,27,1) && PostMessage(w,0x101,27,unchecked((int)0xC0000001));
    }
    public static bool Select(IntPtr w,int owner,IntPtr menu,int i,bool expand) {
        if (menu!=NativeMenu(w,owner)) return false;
        // The high byte of GetMenuState is a count for submenus. Its
        // fourth bit is not MF_SEPARATOR when there are 8, 9, ... children.
        int forbidden=expand?3:0x803;
        if ((GetMenuState(menu,i,0x400)&forbidden)!=0) return false;
        IntPtr result;
        // MN_SELECTITEM selects the exact index. Require confirmation
        // from the live menu before sending Enter or opening a submenu.
        SendMessageTimeout(w,0x1E5,new IntPtr(i),IntPtr.Zero,2,80,out result);
        System.Threading.Thread.Sleep(30);
        if(menu!=NativeMenu(w,owner) || (GetMenuState(menu,i,0x400)&(forbidden|0x80))!=0x80) return false;
        int key=expand?0x27:0x0D;
        return PostMessage(w,0x100,key,1) && PostMessage(w,0x101,key,unchecked((int)0xC0000001));

    }
}
"@
    function Key-For([string]$text) {
        $sha = [Security.Cryptography.SHA256]::Create()
        try { ([BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)),0,8)).Replace('-','').ToLowerInvariant() }
        finally { $sha.Dispose() }
    }
    # Carry the overflow HWND only for a flyout we opened. Bind it and
    # the popup to this icon to reject mixed/stale host responses.
    function Menu-Token([string]$token, [int]$flyout) {
        $tag = [Convert]::ToUInt64((Key-For "$handle|$token|$flyout"),16).ToString('D20')
        "$token" + ":" + $flyout + $tag
    }
    function Menus {
        # A foreign foreground popup must never answer for this application.
        if (!$target.owner) { return }
        $native=[TrayActions]::Popups($target.owner,$true)
        foreach ($w in $native) {
            $m=[TrayActions]::NativeMenu($w,$target.owner)
            if ($m -eq [IntPtr]::Zero) {continue}
            @{token=("$($target.owner):$w" + ":$m"); w=$w; m=$m}
        }
        if ($native.Count) {return}
        foreach ($w in [TrayActions]::Popups($target.owner,$false)) {
            try {
                $window=$el::FromHandle($w)
                $info=$window.Current
                if ($info.IsOffscreen -or $info.ProcessId -ne $target.owner) {continue}
                if ($info.ControlType -ne [System.Windows.Automation.ControlType]::Menu -and
                    $info.ClassName -notlike 'WindowsForms10.Window.20808.*' -and
                    $info.ClassName -notmatch '^Qt[0-9]+QWindowPopup') {
                    # WPF, WinUI and Chromium can wrap a menu in a popup pane.
                    # Search this owner's popup only, never the desktop or a document.
                    $filter=[System.Windows.Automation.PropertyCondition]::new($el::ControlTypeProperty,[System.Windows.Automation.ControlType]::Menu)
                    $inner=$window.FindFirst($scope::Descendants,$filter)
                    if (!$inner -or $inner.Current.ProcessId -ne $target.owner -or $inner.Current.IsOffscreen) { continue }
                    $window=$inner
                }
                @{token=("$($target.owner):$w" + ":0"); w=$w; m=[IntPtr]::Zero; element=$window}
            } catch [System.Windows.Automation.ElementNotAvailableException] {continue}
              catch [Runtime.InteropServices.COMException] {continue}
        }
    }
    function Accessible-Commands($popup) {
        try { $choices=[TrayActions]::Accessible($popup.w,$target.owner,-1) }
        catch { return }
        foreach ($choice in $choices) {
            $id=Key-For "$($popup.token)|$($choice.index)|$($choice.label)"
            $desc=@{id=$id; name=$choice.label; enabled=!($choice.state -band 1); checked=[bool]($choice.state -band 16); submenu=[bool]($choice.state -band 0x40000000); separator=$choice.separator}
            @{description=$desc; action=$choice; msaa=$true}
        }
    }
    function Commands($popup) {
        $m = $popup.m
        $separator=$false
        if ($m -ne [IntPtr]::Zero) {
            $n = [TrayActions]::GetMenuItemCount($m)
            $labels=$null
            for ($i=0; $i -lt [Math]::Min(128,$n); $i++) {
                $flags = [TrayActions]::GetMenuState($m,$i,0x400)
                if ($flags -eq -1) { continue }
                $child = [TrayActions]::GetSubMenu($m,$i)
                if ($child -eq [IntPtr]::Zero -and ($flags -band 0x800)) { $separator=$true; continue }
                $name = [TrayActions]::Label($m,$i)
                if (!$name) {
                    # Some owner-drawn menus expose text only through MSAA.
                    if ($null -eq $labels) {
                        $labels=@{}
                        try {
                            foreach ($choice in [TrayActions]::Accessible($popup.w,$target.owner,$n)) {
                                $labels[$choice.index-1]=$choice.label
                            }
                        } catch { }
                    }
                    $name=$labels[$i]
                }
                if (!$name) { continue }
                $id = Key-For "$($popup.token)|$i|$([TrayActions]::GetMenuItemID($m,$i))|$child|$name"
                $label=$name -replace '&(&?)', '$1'
                $desc = @{id=$id; name=$label; enabled=!($flags -band 3); checked=[bool]($flags -band 8); submenu=($child -ne [IntPtr]::Zero); separator=$separator}
                @{description=$desc; index=$i; child=$child}
                $separator=$false
            }
        } else {
            if ($popup.element.Current.ClassName -like 'WindowsForms10.Window.20808.*') {
                $choices=@(Accessible-Commands $popup)
                if ($choices.Count) { $choices; return }
            }
            $itemFilter = [System.Windows.Automation.PropertyCondition]::new($el::ControlTypeProperty,[System.Windows.Automation.ControlType]::MenuItem)
            $ruleFilter = [System.Windows.Automation.PropertyCondition]::new($el::ControlTypeProperty,[System.Windows.Automation.ControlType]::Separator)
            $filter = [System.Windows.Automation.OrCondition]::new([System.Windows.Automation.Condition[]]@($itemFilter,$ruleFilter))
            $entries=$popup.element.FindAll($scope::Children,$filter)
            if (!$entries.Count) { $entries=$popup.element.FindAll($scope::Descendants,$filter) }
            $provided=$false
            foreach ($entry in $entries | Select-Object -First 128) {
                $info=$entry.Current
                if ($info.ControlType -eq [System.Windows.Automation.ControlType]::Separator) { $separator=$true; continue }
                if (!$info.Name -or $info.IsOffscreen -or $info.ProcessId -ne $target.owner) { continue }
                $id = Key-For "$($popup.token)|$($entry.GetRuntimeId() -join '.')|$($info.Name)"
                $action=$toggle=$null
                $expand=$entry.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$action)
                if ($expand -and $action.Current.ExpandCollapseState -eq 'LeafNode') { $expand=$false }
                if (!$expand) { [void]$entry.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$action) }
                [void]$entry.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern,[ref]$toggle)
                $desc=@{id=$id; name=$info.Name; enabled=($info.IsEnabled -and (!!$action -or !!$toggle)); checked=($toggle.Current.ToggleState -eq 'On'); submenu=$expand; separator=$separator}
                @{description=$desc; action=$action; toggle=$toggle}
                $provided=$true
                $separator=$false
            }
            if (!$provided) { Accessible-Commands $popup }
        }
    }
    function Close-Overflow($opened) {
        if (!$opened -or !$nativeProbe) {return}
        $wnd=[IntPtr]$opened
        try {
            # Explorer retains a UIA root with IsOffscreen=false after
            # hiding its HWND. Toggling it again would reopen the flyout.
            if (![TrayProbe]::Shown($wnd)) {return}
            $fly=$el::FromHandle($wnd)
            if (!$fly -or
                $fly.Current.ClassName -notin @('TopLevelWindowForOverflowXamlIsland','NotifyIconOverflowWindow') -or
                (Get-Process -Id $fly.Current.ProcessId).ProcessName -ne 'explorer') {return}
            $bar=Shell-Root 'Shell_TrayWnd'
            if ($bar.Current.ProcessId -ne $fly.Current.ProcessId) {return}
            # First let the Windows menu finish dismissing. Escape is sent
            # only to the verified flyout's own focused control.
            for ($i=0; $i -lt 8; $i++) {
                Start-Sleep -Milliseconds 35
                if (![TrayProbe]::Shown($wnd)) {return}
                if ($i -eq 2) { [TrayActions]::DismissFlyout($wnd,$fly.Current.ProcessId) }
            }
            $filter=[System.Windows.Automation.PropertyCondition]::new($el::AutomationIdProperty,'SystemTrayIcon')
            $arrows=@($bar.FindAll($scope::Descendants,$filter) | Where-Object {$_.Current.ClassName -eq 'SystemTray.NormalButton'})
            if ($arrows.Count -eq 1) {
                $toggle=$arrows[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
                if ([TrayProbe]::Shown($wnd)) { $toggle.Invoke() }
            }
        } catch [System.Windows.Automation.ElementNotAvailableException] { }
    }
    $opened=0
    $preserve=$false
    $stage='prepare'
    if ($data.item -and !$data.menu) { throw 'Missing menu token' }
    if ($data.button -and $data.button -notin @('left','right')) { throw 'Unsupported button' }
    if ($data.menu -and !$target.owner) { throw 'No menu owner' }
    try {
        $earlier = @()
        if ($target.owner) { $earlier = @(Menus) }
        if ($data.menu) {
            $stage='command'
            if ($data.menu -cnotmatch '^([0-9]+:[0-9]+:[0-9]+):([0-9]{1,10})[0-9]{20}$') {throw 'Invalid menu'}
            $token=$Matches[1]
            $flyout=[int]$Matches[2]
            if ($data.menu -cne (Menu-Token $token $flyout)) { throw 'Invalid menu token' }
            $popup = $earlier | Where-Object { $_.token -ceq $token }
            # A click outside the menu may already have closed it. The
            # tray flyout we opened is still ours to release.
            if (!$popup -and $earlier.Count) {
                if ($data.item -ceq 'dismiss') { 'activated'; return }
                throw 'Menu changed'
            }
            $opened=$flyout
            if ($data.item -ceq 'dismiss') {
                if ($popup -and ![TrayActions]::Cancel($popup.w,$target.owner)) {
                    # A simultaneous choice or outside click can beat our cancel.
                    Start-Sleep -Milliseconds 60
                    if (@(Menus | Where-Object { $_.token -ceq $token }).Count) { throw 'Menu changed' }
                }
                'activated'
                return
            }
            if (!$popup) { 'activated'; return }
            $command = Commands $popup | Where-Object { $_.description.id -ceq $data.item }
            if (!$command.description.enabled) { throw 'Menu item changed' }
            $expand = $command.description.submenu
            if ($command.action) {
                if ($expand -and !$command.msaa) { $command.action.Expand() } else { $command.action.Invoke() }
            } elseif ($command.toggle) {
                $command.toggle.Toggle()
            } elseif (![TrayActions]::Select($popup.w,$target.owner,$popup.m,$command.index,$expand)) {
                throw 'Menu is unavailable'
            }
            if (!$expand) { 'activated'; return }
        } else {
            function Find-Button {
                if ($target.source) { return $target.source }
                $r = [TrayProbe]::Locate($target.owner,$target.uid,$target.guid)
                if (!$r) { throw 'Icon disappeared' }
                $candidatesAtPoint = @(Read-Buttons | Where-Object { $_.bounds.Contains(($r.Left+$r.Right)/2,($r.Top+$r.Bottom)/2) })
                if ($candidatesAtPoint.Count -eq 1) { return $candidatesAtPoint[0] }
            }
            $entry = Find-Button
            if (!$entry) {
                # Confirm the shell maps this icon specifically to the overflow
                # button. Its position depends on the taskbar and current DPI.
                $r = [TrayProbe]::Locate($target.owner,$target.uid,$target.guid)
                $bar=Shell-Root 'Shell_TrayWnd'
                if ((Get-Process -Id $bar.Current.ProcessId).ProcessName -ne 'explorer') {throw 'Not Explorer'}
                $filter=[System.Windows.Automation.PropertyCondition]::new($el::AutomationIdProperty,'SystemTrayIcon')
                $arrow=@($bar.FindAll($scope::Descendants,$filter) | Where-Object {
                    $_.Current.ClassName -eq 'SystemTray.NormalButton' -and
                    $_.Current.BoundingRectangle.Contains(($r.Left+$r.Right)/2,($r.Top+$r.Bottom)/2)
                })
                if (!$r -or $arrow.Count -ne 1) { throw 'No overflow button' }
                $flyouts=@('TopLevelWindowForOverflowXamlIsland','NotifyIconOverflowWindow')
                $previous=@(foreach ($cls in $flyouts) { (Shell-Root $cls).Current.NativeWindowHandle })
                $chevron=$arrow[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
                $chevron.Invoke()
                for ($i=0; $i -lt 12; $i++) {
                    Start-Sleep -Milliseconds 50
                    if (!$opened) {
                        foreach ($cls in $flyouts) {
                            $fly=Shell-Root $cls
                            if ($fly -and $fly.Current.ProcessId -eq $bar.Current.ProcessId -and
                                $fly.Current.NativeWindowHandle -notin $previous) {
                                $opened=$fly.Current.NativeWindowHandle
                                break
                            }
                        }
                    }
                    $entry = Find-Button
                    if ($entry) {
                        Start-Sleep -Milliseconds 190
                        break
                    }
                }
            }
            $primary = !$data.button -or $data.button -eq 'left'
            if (!$entry -or ($primary -and !$entry.action) -or !$entry.item.Current.IsEnabled -or
                (Find-Button).item -ne $entry.item) { throw 'No active button' }
            if ($primary) {
                $stage='activate'
                $entry.action.Invoke()
                if (!$target.owner) { 'activated'; return }
            } else {
                for($f=0;$f -lt 3;$f++) {
                    $entry.item.SetFocus()
                    Start-Sleep -Milliseconds 80
                    if ($el::FocusedElement -eq $entry.item) {break}
                }
                if ($el::FocusedElement -ne $entry.item -or (Find-Button).item -ne $entry.item) {
                    throw 'Tray focus changed'
                }
                $stage='context'
                if (![TrayActions]::Context([IntPtr]$entry.root.Current.NativeWindowHandle)) {throw 'Tray focus changed'}
                # An exposed shell button can support a context click without
                # disclosing an app identity. Leave its native UI to Windows.
                if (!$target.owner) { 'activated'; return }
            }
        }
        $stage='read'
        # Primary activation can open a menu too. Only claim a new,
        # readable popup owned by this application. Keep ordinary clicks
        # responsive and leave custom, inaccessible windows alone.
        $attempts = if ($primary) { 10 } else { 24 }
        $clock=[Diagnostics.Stopwatch]::StartNew()
        for ($wait=0; $wait -lt $attempts -and $clock.ElapsedMilliseconds -lt 2300; $wait++) {
            Start-Sleep -Milliseconds 60
            $unreadable=$false
            foreach ($candidate in Menus) {
                if ($candidate.token -in $earlier.token -or ($command.child -and $command.child -ne $candidate.m)) { continue }
                try {
                    $items = @(Commands $candidate | ForEach-Object {
                        $entry=$_.description
                        $label=($entry.name -replace '[\x00-\x08\x0a-\x1f]', ' ').Trim()
                        if ($label) {
                            $entry.name=$label.Substring(0,[Math]::Min(512,$label.Length))
                            $entry
                        }
                    })
                } catch [System.Windows.Automation.ElementNotAvailableException] {continue}
                  catch [Runtime.InteropServices.COMException] {continue}
                $unreadable=$true
                if (!$items.Count) { continue }
                $body = ConvertTo-Json -Compress -Depth 4 -InputObject @{menu=(Menu-Token $candidate.token $opened);items=$items}
                $preserve=$true
                [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($body))
                return
            }
        }
        # A successfully delivered click can open a normal window, do
        # nothing, or be dismissed before the menu is read. Never repeat it.
        if ($primary -or !$unreadable) { 'activated'; return }
        'tray-error:unreadable'
    } catch {
        # Do not return exception text, labels or paths. Only preparation
        # failures are safe to repeat: no app action has been sent yet.
        "tray-error:$stage"
        return
    } finally {
        if ($opened -and !$preserve) { Close-Overflow $opened }
    }
    return
}
# End tray actions
# Fit the session reply even with many large snapshots. Drop artwork
# before dropping any names or action handles.
$body = ConvertTo-Json -Compress -InputObject $out.ToArray()
if ([Text.Encoding]::UTF8.GetByteCount($body) -gt 48000) {
    $bytes = [Text.Encoding]::UTF8.GetByteCount($body)
    foreach ($row in $out | Sort-Object { $_.png.Length } -Descending) {
        $bytes -= $row.png.Length
        $row.Remove('png')
        if ($bytes -le 48000) { break }
    }
    $body = ConvertTo-Json -Compress -InputObject $out.ToArray()
}
[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($body))
