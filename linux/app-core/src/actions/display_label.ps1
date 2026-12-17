# The host supplies $label. An empty string means restore. Only Device Manager's
# friendly name belongs here. Never write a device ID, a display driver name or a
# property of the PCI render adapter. A second matching display is ambiguous.
$ErrorActionPreference = 'Stop'
try {
    $displays = @(Get-PnpDevice -PresentOnly -Class Display | Where-Object {
        $_.InstanceId -like 'ROOT\DISPLAY\*' -and
        (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_HardwareIds).Data -contains 'Root\GuesthouseDisplay'
    })
    if ($displays.Count -ne 1) { throw 'Expected exactly one active GPU-PV display.' }
    $instance = $displays[0].InstanceId

    # Configuration Manager checks access and can also remove a property which
    # did not exist originally. Do not edit the protected Enum registry tree.
    if (-not ('GpuPvDisplayLabel' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public sealed class GpuPvDisplayLabel {
    [StructLayout(LayoutKind.Sequential)]
    struct Key { public Guid id; public uint pid; }
    Key friendlyName = new Key { id = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 14 };
    uint node;
    const uint StringType = 0x12, EmptyType = 0, NoSuchValue = 0x25;

    [DllImport("cfgmgr32.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
    static extern uint CM_Locate_DevNodeW(out uint node, string instance, uint flags);
    [DllImport("cfgmgr32.dll", ExactSpelling = true)]
    static extern uint CM_Get_DevNode_PropertyW(uint node, ref Key key, out uint type,
        [Out] byte[] buffer, ref uint length, uint flags);
    [DllImport("cfgmgr32.dll", ExactSpelling = true)]
    static extern uint CM_Set_DevNode_PropertyW(uint node, ref Key key, uint type,
        byte[] buffer, uint length, uint flags);

    static void Check(uint code) {
        if (code != 0) throw new InvalidOperationException("Configuration Manager returned " + code);
    }
    public GpuPvDisplayLabel(string instance) {
        Check(CM_Locate_DevNodeW(out node, instance, 0));
    }
    public string Read() {
        byte[] buffer = new byte[2048];
        uint type, length = (uint)buffer.Length;
        uint code = CM_Get_DevNode_PropertyW(node, ref friendlyName, out type, buffer, ref length, 0);
        if (code == NoSuchValue) return null;
        Check(code);
        if (type != StringType || length < 2 || length % 2 != 0 ||
            buffer[length-2] != 0 || buffer[length-1] != 0)
            throw new InvalidOperationException("Unexpected display name format");
        return Encoding.Unicode.GetString(buffer, 0, (int)length - 2);
    }
    public void Write(string name, bool remove) {
        byte[] data = remove ? null : Encoding.Unicode.GetBytes(name + "\0");
        Check(CM_Set_DevNode_PropertyW(node, ref friendlyName, remove ? EmptyType : StringType,
            data, remove ? 0 : (uint)data.Length, 0));
    }
}
'@
    }
    $display = [GpuPvDisplayLabel]::new($instance)
    $before = $display.Read()
    $path = 'HKLM:\SOFTWARE\Guesthouse'
    $record = 'GpuPvDisplayLabel'
    $saved = $null
    if (Test-Path -LiteralPath $path) {
        $raw = (Get-ItemProperty -LiteralPath $path).$record
        if ($raw) { $saved = ConvertFrom-Json -InputObject $raw }
    }
    if ($saved) {
        if ($saved.Instance -ne $instance -or -not $saved.Applied -or
            $null -eq $saved.PSObject.Properties['Original'] -or
            $null -eq $saved.PSObject.Properties['Previous']) { throw 'Unexpected display label record.' }
        # Previous covers an interruption between saving the record and setting
        # the label. Any other name may belong to the user or an updated driver.
        if ($before -cne $saved.Applied -and $before -cne $saved.Previous) {
            if (-not $label) { Remove-ItemProperty -LiteralPath $path -Name $record }
            'kept user display name'
            return
        }
        $original = $saved.Original
    } else {
        if (-not $label) { 'kept original display name'; return }
        $original = $before
    }

    if ($label) {
        if ($before -ceq $label) { 'kept GPU-PV display label'; return }
        $desired = $label
        # Keep the original, including an absent property, in this guest's
        # snapshot. Switching host cards only changes the latest applied label.
        if (-not (Test-Path -LiteralPath $path)) { New-Item -Path $path | Out-Null }
        $state = @{ Instance = $instance; Original = $original; Previous = $before; Applied = $label }
        $json = ConvertTo-Json -InputObject $state -Compress
        New-ItemProperty -LiteralPath $path -Name $record -Value $json -PropertyType String -Force | Out-Null
    } else {
        $desired = $original
    }

    if ($before -cne $desired) {
        if ($display.Read() -cne $before) { throw 'The display name changed while it was being read.' }
        $display.Write($desired, ($null -eq $desired))
        if ($display.Read() -cne $desired) { throw 'Windows did not confirm the display name.' }
    }
    if ($label) {
        # The write completed. A later change back to the previous name now
        # counts as a user edit, including a change back to the original name.
        $state.Previous = $desired
        $json = ConvertTo-Json -InputObject $state -Compress
        New-ItemProperty -LiteralPath $path -Name $record -Value $json -PropertyType String -Force | Out-Null
    } else {
        Remove-ItemProperty -LiteralPath $path -Name $record
    }
    'updated GPU-PV display label'
} catch {
    "FAILED display label: $($_.Exception.Message)"
}
