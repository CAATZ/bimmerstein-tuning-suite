# BimmerStein Tuning Suite 0.2.0 Beta 4 · Rust Preview

Beta 4 makes it easier to follow the same cell across two BINs, check a resampled map against its source and compare the timing of two recorded runs.

## What’s new

- **Paired maps** use one zoom level with **Shared scale** enabled. Choose **Fit** in either window to line up the rows and columns, even when one map has longer labels or values.
- **Link selection** highlights the active row and column in both maps as soon as you pair them. Turn off **Shared scale** to zoom independently. Scrolling either map still follows the corresponding cells in the other.
- **Map Studio** keeps Source and Result aligned when you open **Split view** or switch layers after scrolling. A longer value or breakpoint on one side now gets enough room on both sides.
- **Logger** includes both recordings when fitting the time axis in **Compare CSV…**. With a manual Y range and **Visible data only** on the X axis, you can see when each recording reached that range.

## Getting started

**Upgrading from Beta 2 or Beta 3?** Choose **Help → Software updates…** or download the matching package. Beta 1 users can upgrade directly to Beta 4 with a manual download. Back up your files and settings, then close the editor and Logger before running Setup manually.

- **Windows 10 or 11, 64-bit** — Run the `windows-x64` installer or extract the entire x64 portable ZIP into a fresh folder and run `BimmerStein-Tuning-Suite.exe`.
- **Windows 10, 32-bit** — Run the `windows-x86` installer.
- **Windows 7 SP1, experimental** — Choose **Win7 x64** for 64-bit Windows or **Win7 x86** for 32-bit Windows. Both now include WebView2 109 for this app only. You still need the Universal C Runtime (KB2999226 or later). WebView2 109 no longer receives security updates.

Already running Beta 4 on Windows 7? Run the refreshed installer directly to get the included runtime. Setup shows the destination before installing and reuses an existing folder on upgrades. If a browser cache file is busy when you close the app, the Windows 7 build retries cleanup on the next launch. Windows 10 and 11 packages are unchanged and use the system WebView2 Runtime.

Setup installs for your Windows account. All builds share the same Rust profile. The executables are unsigned. The in-app updater verifies signed release information and checks the downloaded package before use.

To explore without a vehicle, run `.\BimmerStein-Tuning-Suite.exe --demo` in PowerShell from the application folder. Press **Ctrl+L** for Logger and choose **More sources → Demo data**. Open **Help → User Manual** for the offline guide.

## Before using the preview

- Work on a copy. **Save** overwrites the selected file. Use **Save As** for a new file, then check the checksum status and reopen the result.
- Logger testing covers replay and simulation. Physical adapters and vehicle communication remain unverified. The suite does not flash ECUs.
- Testing across different Windows display scales and monitors is ongoing. Python plugins require the Python edition.
- Dyno results are estimates. Check the vehicle profile, gear and units before interpreting a run.
