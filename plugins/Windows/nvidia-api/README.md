# Native NVIDIA API for Windows

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

Choose a shared NVIDIA card for one Windows machine, display its model in Device Manager, report its board IDs or select the driver's own 64-bit NVAPI. Windows keeps the GPU-PV render device and Linux retains access to the card. Every control is optional. The default follows your machine settings.

This ZIP needs the Linux fork with NVIDIA GPU-PV controls version 2, its matching daemon and Windows resources. Check `guesthouse-vm plugins list --json` for `"host_controls":{"nvidia_gpu_pv":2}` before installing. A host missing the field needs its first update. Earlier hosts reject the new manifest and can still use their existing plugins. The ZIP includes no executable, driver or certificate.

| Setting | What changes at the next full start |
|---|---|
| Shared NVIDIA GPU at next full start | Select a GPU offered by the host or **Machine setting** to follow the original choice. |
| Show host GPU on the GPU-PV display | Windows Device Manager can show which physical NVIDIA card backs the virtual display. |
| Use native NVAPI at next full start | Windows programs that load the System32 copy of 64-bit NVAPI get NVIDIA's own library after verification. |
| Report board IDs at next full start | Report the board maker and model to applications that request physical adapter IDs. |

## What Windows sees

The physical adapter query has separate fields for the chip and the board. For example, a board built by another manufacturer can use an NVIDIA chip. With board reporting enabled, the daemon uses the PCI subsystem pair read from that card. If the card supplies no usable pair, the usual reply remains in place. Turn the option off and perform a full shutdown and start to restore the previous behavior.

The information is available through [D3DKMT_QUERY_DEVICE_IDS](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_query_device_ids). The Device Manager label, virtual PCI IDs and DXGI description are separate. Applications can still recognize GPU-PV. The plugin provides no PCI passthrough or driver signing.

**DLSS may stop working.** The usual compatibility wrapper helps NVIDIA software match the virtual adapter to the Direct3D device. Some applications lose that match with the original library. Start with the saved Guesthouse setting for games that require DLSS.

## Enable it on one machine

1. Package the folder from the repository root with Python 3.11 or later.

   ```sh
   python3 -B plugins/pack.py plugins/Windows/nvidia-api nvidia-api.zip
   ```

2. Select an installed Windows machine using NVIDIA GPU-PV and a virtual disk image. Choose **Plugins → Choose ZIP → Install and Turn On**.
3. Open the plugin options and choose the shared GPU or switches you want. Leave native NVAPI off to try the display label with your existing DLSS setting.
4. Shut down Windows normally. Start the machine from Guesthouse and wait for startup to finish before opening a game. Restarting a program ensures it loads the current DLL.

The choice belongs to one machine. Installation, physical system drives, other GPU vendors and other guest operating systems retain their normal behavior. The package contains only a manifest, this guide and the license. It requests no plugin permissions.

## Selecting a shared card

The selector lists the available NVIDIA cards supported by the hardware page. Each choice pins a physical PCI address in the plugin settings for this machine. The GPU stays shared with Linux. The host checks the selected GPU and the existing VRAM cap before launching Windows. If the card disappears, select **Machine setting** or another available GPU. If the cap is too high for a smaller card, adjust it in Hardware or select the original GPU.

For example, select a second card from the command line using an address returned by the first command. Replace `MACHINE` and the sample address with your own.

```sh
guesthouse-vm plugins list MACHINE --json
guesthouse-vm plugins set MACHINE nvidia-api nvidia_adapter 0000:02:00.0
guesthouse-vm plugins set MACHINE nvidia-api nvidia_adapter "Machine setting"
```

The last command resets the selection. Apply either choice with a full shutdown and startup. A Windows restart within the same VM keeps the current card. The host tracks that card for the viewer, GPU sensors and shared VRAM while Windows is running. Disabling or removing the plugin restores the saved hardware selection on the next start. Neither the machine file nor global Setup is rewritten.

## Device Manager display label

On each full start the host looks up the NVIDIA card assigned to the machine by its PCI address. With **Machine setting**, a machine on the Setup default follows the card chosen in Setup. For example, Windows might show **NVIDIA GeForce RTX 4080 (GPU-PV display, host PCI 10DE:2704)**. The model comes from the host's PCI name database. If the product name is unavailable, the numerical host device ID still identifies the model. The plugin leaves the label alone if it cannot identify the selected card.

The built-in startup action uses Windows Configuration Manager to set [DEVPKEY_Device_FriendlyName](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/devpkey-device-friendlyname) on exactly one active `Root\GuesthouseDisplay` instance. It waits for the machine to use its NVIDIA render package. Reopen Device Manager if its list has not refreshed. PowerShell can also show the two devices separately.

```powershell
Get-PnpDevice -PresentOnly -Class Display | Select-Object FriendlyName, InstanceId
```

The host PCI number in the label describes the backing card. The PCI hardware ID of the Windows render adapter stays virtual so the virtual render driver keeps its binding. The action leaves DXGI, the Vulkan and OpenGL driver description, driver providers and signatures alone. It cannot turn GPU-PV into PCI passthrough or add graphics capabilities.

The guest keeps the prior name, including an absent property, in a single `GpuPvDisplayLabel` value under `HKLM\SOFTWARE\Guesthouse`. This lets a restored snapshot carry its own original name. Turn off the switch, disable the plugin or remove it, then fully shut down and start the machine with this fork to restore the previous property. A manual change made afterward takes precedence. If Windows refuses the update, check the startup log for `GPU-PV label`. The regular graphics startup proceeds independently.

## Native NVAPI updates and recovery

On each full start, the host compares the SHA-256 of `nvapi64.dll` from the current Windows driver package with the copy in the guest's HostDriverStore. A match allows the usual NVAPI restore operation. A matching System32 copy stays in place. After replacement, the host checks the new copy and tries to put the previous one back if copying or verification fails.

If the source is missing or differs, the plugin leaves the existing System32 copy in place and the start reports a warning. Check the driver package and the start log, especially after restoring an older snapshot. A driver update needs no new plugin ZIP. The plugin ships no driver files.

Turn off the switch, disable the plugin or remove it, then fully shut down and start the machine again. Guesthouse follows the machine's saved DLSS setting. If that setting was already off, the native library remains selected.

An application may report the same GPU name and driver version with either library. To check the 64-bit file itself, open 64-bit PowerShell in Windows after startup and run the following.

```powershell
(Get-Item "$env:windir\System32\nvapi64.dll").VersionInfo | Select-Object CompanyName, FileVersion
```

With the native library active, the publisher information should identify NVIDIA and the version should match the Windows driver package selected by Guesthouse. The Linux graphics driver has its own version.

## Why the render adapter keeps its virtual PCI ID

A separate, offline simulation used `1AF4:10FA` from [QEMU's experimental PCI range](https://www.qemu.org/docs/master/specs/pci-ids.html). The host's argument builder could replace the single virtual render device's PCI identifiers without changing the remaining launch arguments. With simulated package approvals and boot results, disabling the trial, removing it or failing to confirm a boot restored the original launch arguments. These checks exercised the host's launch plan only. They did not start Windows or test a driver binding.

The current GPU health check would miss that experimental device. The startup code would also request another VM launch because it expects the normal render ID. The existing Windows package setup replaces earlier render certificates, so reusing it for a second package could invalidate the path back to the original driver. This plugin never stages a second driver or changes certificate stores.

A live trial would require a separate trusted driver package, confirmation that the original package remains usable, and startup checks that agree on the selected device. Recovery would have to work even when the Windows agent cannot start. Driver updates and snapshot restores would each require fresh validation before another trial.
