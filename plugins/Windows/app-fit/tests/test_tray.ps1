# Run with pwsh -NoProfile -NonInteractive -File tests/test_tray.ps1.
# Exercise the actual parser and post-click loop against a synthetic menu.
# No shell, user32, UI Automation, or real notification icon is accessed.
$ErrorActionPreference='Stop'
$src=Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../tray.ps1')
$errors=$null
$tokens=$null
$ast=[Management.Automation.Language.Parser]::ParseInput($src,[ref]$tokens,[ref]$errors)
if ($errors.Count) {throw $errors[0]}
foreach ($func in $ast.FindAll({param($a) $a -is [Management.Automation.Language.FunctionDefinitionAst]},$true)) {
    if ($func.Name -in 'Key-For','Menu-Token','Commands') {
        . ([scriptblock]::Create($func.Extent.Text))
    }
}

Add-Type @"
using System;
public class TrayActions {
    public static int GetMenuItemCount(IntPtr m) {return 5;}
    public static int GetMenuItemID(IntPtr m,int i) {return i;}
    public static int GetMenuState(IntPtr m,int i,int flags) {
        return new int[]{ 8, 0x800, 0x810, 1, 0 }[i];
    }
    public static IntPtr GetSubMenu(IntPtr m,int i) {return new IntPtr(i==2?300:0);}
    public static string Label(IntPtr m,int i) {
        return new string[]{"&One && two", "", "&Eight", "Disabled", ""}[i];
    }
    public class Choice {
        public string label;
        public int index;
    }
    public static Choice[] Accessible(IntPtr w,int owner,int expected) {
        if (expected!=5 || owner!=78) throw new InvalidOperationException();
        return new Choice[]{new Choice{index=5,label="Drawn"}};
    }
    public static int clicks;
    public static bool Context(IntPtr w) {clicks++;return true;}
}
public class Button {
    public static Button FocusedElement;
    public Button Current { get { return this; } }
    public bool IsEnabled { get { return true; } }
    public int NativeWindowHandle { get { return 555; } }
    public void SetFocus() {FocusedElement=this;}
}
"@
$script:target=@{owner=78}
$popup=@{m=[IntPtr]100;w=[IntPtr]200;token='78:200:100'}
$rows=@(Commands $popup)
if ($rows.Count -ne 4 -or $rows[0].description.name -cne 'One & two' -or !$rows[0].description.checked) {
    throw "Wrong native menu"
}
if (!$rows[1].description.separator -or !$rows[1].description.submenu -or $rows[1].index -ne 2) {
    throw "The eighth child must not hide its menu"
}
if ($rows[2].description.enabled -or $rows[3].description.name -cne 'Drawn') {
    throw "Disabled or owner-drawn item lost"
}
'PASS separators, native commands, owner-drawn names, and eight-child submenu'

function Start-Sleep([int]$Milliseconds) { }
function Menus {
    $probe.poll++
    if ($probe.poll -ge $appear -and $probe.poll -lt $gone) { $popup }
}
function Close-Overflow($opened) { throw 'Unexpected overflow' }
$script:el=[Button]
$script:handle='78:-1.693'
$section=$src.Substring($src.IndexOf('    $opened=0'),$src.IndexOf('# Fit the session reply')-$src.IndexOf('    $opened=0'))
$run=[scriptblock]::Create("if (1) {"+$section)
function Test-Context([int]$appear,[int]$gone,[bool]$expectedMenu) {
    $probe=@{poll=0}
    $script:data=[PSCustomObject]@{button='right'}
    $item=[Button]::new()
    $script:target=@{source=@{item=$item;root=$item};owner=78}
    [TrayActions]::clicks=0
    $result=& $run
    if ([TrayActions]::clicks -ne 1) {throw "Lost or repeated click"}
    if ($expectedMenu) {
        $menu=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($result))|ConvertFrom-Json
        if ($menu.items.Count -ne 4 -or $menu.menu -cne (Menu-Token $popup.token 0)) {throw 'Bad reply'}
    } elseif ($result -cne 'activated') {throw "Unexpected menu or error $result"}
    "PASS menu=$expectedMenu poll=$($probe.poll)"
}
Test-Context 3 40 $true
Test-Context 18 40 $true
Test-Context 50 60 $false
Test-Context 1 4 $false
