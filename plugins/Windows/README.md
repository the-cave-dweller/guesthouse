# Windows guests on Linux

[Current package list](../../README.md) · [Install](../GUIDE.md) · [Build](../BUILD.md)

The current ZIPs use [API 1 manifests and programs](../api1/sources/) plus native components built from the source here. [SpatialHub profiles](spatial-game-depth/) ship separately. Older manifests in these directories describe the extended preview host and may be rejected by the current host.

| Component | Source |
|---|---|
| App Windows, viewer and folder helpers | [Windows to Plasma](app-fit/) |
| Desktop icons | [Plasma Icons](plasma-icons/) |
| App menu reader | [Startup Apps](work-apps/) |
| RTX settings | [RTX Frame Generation](rtx-frame-generation/) |
| Session state | [Windows Session Status](session-status/) |
| CPU placement, physical USB and RAM experiments | [PC Workspace](shared-cpu/) |
| Camera and microphone experiments | [Virtual USB](virtual-usb/) |
| NVIDIA startup experiments | [NVIDIA API](nvidia-api/) |

The last two experiments require host features outside API 1. The original Dynamic RAM option also depends on host changes. For historical context see the [archived host documentation](https://github.com/the-cave-dweller/guesthouse-plugins/blob/723d05502a182a37d01156195412f622e302dfdc/docs/plugins.md).
