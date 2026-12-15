# Windows guests on Linux

| Plugin | What it does | How to package |
|---|---|---|
| [Plasma Desktop Integration for Windows](app-fit/) | Wayland windows, pointer mapping and display sizing | Build the viewer first with its script |
| [CPU Sharing for Windows](shared-cpu/) | Live vCPU placement and Linux memory headroom | ZIP the folder directly |
| [Windows Session Status](session-status/) | Small example that shows sign-in state | ZIP the folder directly |

All three run on Linux. The viewer uses Guesthouse's existing Windows helper. None installs an extra Windows service. The [two-sided example](../example/) illustrates the Windows payload contract.
