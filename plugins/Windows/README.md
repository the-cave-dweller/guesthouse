# Windows guests on Linux

| Plugin | What it does | How to package |
|---|---|---|
| [Plasma Desktop Integration for Windows](app-fit/) | Wayland windows, color and pointer sharing, Dolphin, folder links, System Monitor and selected app termination | Build the viewer first with its script |
| [PC Workspace for Windows](shared-cpu/) | CPU placement, resource checks, manual USB and local display aliases | ZIP the folder directly |
| [Startup Apps for Windows](work-apps/) | Choose Start menu apps to open at sign-in | Build the reader first with its script |
| [Windows Session Status](session-status/) | Small example that shows sign-in state | ZIP the folder directly |

These plugins run on Linux. The viewer uses Guesthouse's existing Windows helper. None installs an extra Windows service. The [two-sided example](../example/) illustrates the Windows payload contract.

The plugins in this directory are licensed under **GPL-2.0-or-later**. Each packaged plugin includes its own copy of the license.
