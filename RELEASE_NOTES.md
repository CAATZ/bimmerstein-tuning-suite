# BimmerStein Tuning Suite 0.2.0 Beta 1 · Rust Preview

The first Rust preview introduces a redesigned workspace for editing maps and reviewing logs. Open a table beside its 3D surface, compare the same map across ROMs, or save a group of windows to reopen on another file.

The preview runs on Windows 10 and 11 x64. It keeps its own settings and can run alongside the Python edition. No Python installation is required.

## What’s new

- **Flexible layouts** — Let the editor arrange windows automatically or drag a divider to give a map more room. Switch to **Freeform** and back without losing pane order or divider positions. **Fit** keeps more cells visible in compact windows.
- **Faster navigation** — Press **Ctrl+K** to find a table across open ROMs or **Ctrl+P** to search commands. Compare tables within a ROM or across files, inspect byte differences and preview imports.
- **Map Studio** — Edit cells, resample axes and inspect linked curves and 3D surfaces. In **Split view**, link the selection across Source and Result, then check **Difference** before applying changes.
- **Redesigned Logger** — Customize gauges, inspect a CSV interval at full resolution and export plots. Dyno and elapsed-time capture keep running while you switch tabs.

## Getting started

Choose the **Setup.exe** download for a per-user installation or extract the **Windows x64 portable ZIP** and run `BimmerStein-Tuning-Suite.exe`. Both packages are unsigned, require Microsoft Edge WebView2 Runtime and share the same Rust profile.

To explore without a vehicle, run `.\BimmerStein-Tuning-Suite.exe --demo` in PowerShell from the application folder. Press **Ctrl+L** for Logger and choose **More sources → Demo data**. Open **Help → User Manual** for the offline guide.

## Before using the preview

- Work on a copy. **Save** overwrites the selected file. Use **Save As** for a new file, then check the checksum status and reopen the result.
- Logger testing covers replay and simulation. Physical adapters and vehicle communication remain unverified. The suite does not flash ECUs.
- Testing across different Windows display scales and monitors is ongoing. Python plugins require the Python edition.
- Dyno results are estimates. Check the vehicle profile, gear and units before interpreting a run.
