# Windows guests on Linux

| Plugin | What it does | How to package |
|---|---|---|
| [Plasma Desktop Integration for Windows](app-fit/) | Wayland windows, pointer mapping and display sizing | Build the viewer first with its script |
| [CPU Sharing for Windows](shared-cpu/) | Live vCPU placement and Linux memory headroom | ZIP the folder directly |
| [Startup Apps for Windows](work-apps/) | Choose Start menu apps to open at sign-in | Build the reader first with its script |
| [Display Labels for Windows](display-labels/) | Local GPU and virtual display labels by machine | ZIP the folder directly |
| [Work Devices for Windows](desk-devices/) | Resource check and user-operated USB controls | ZIP the folder directly |
| [Windows Session Status](session-status/) | Small example that shows sign-in state | ZIP the folder directly |

These plugins run on Linux. The viewer uses Guesthouse's existing Windows helper. None installs an extra Windows service. The [two-sided example](../example/) illustrates the Windows payload contract.

The plugins in this directory are licensed under **GPL-2.0-or-later**. Each packaged plugin includes its own copy of the license.
