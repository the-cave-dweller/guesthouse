# Adaptive theme preview

This optional plugin opens one test window for the signed-in Windows user. It samples the current Qt style, including the active Kvantum theme when selected. It sends rendered controls and palette values to the preview. Other applications and Windows personalization settings are left alone.

Use **Show the Windows test window** to start or remove the preview. Closing the test window keeps it closed until you toggle the option again. Turn the option off and back on to resample immediately. The daily style check is independent of the preview lifetime. The test window exits when the session stops renewing it.

For KWin frames and header preferences on integrated application windows, use [Adaptive theme in the translation layer](../app-fit/README.md#adaptive-theme).

## Build

Run `bash plugins/Windows/plasma-style/pack.sh` from the repository root. The script needs Rust and the sibling app-fit style sampler. Package the resulting `target/plugins/plasma-style` directory. The runtime requires PySide6 on Linux and Guesthouse session tools in Windows.
