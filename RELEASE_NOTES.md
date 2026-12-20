# BimmerStein Tuning Suite 0.2.0 Beta 2 · Rust Preview

Beta 2 shows where your calculated airflow curve reaches the table limit. See the first affected voltage, compare curves and decide whether to apply the capped values or revise your setup.

## What’s new

- **Airflow scaling** highlights every limited point and shows the requested and stored values side by side. Undo the entire change in one step.
- **Map Studio** distinguishes limited cells from rounding in edits, resampling and repairs. Review the exact stored result before applying it to the ROM.
- **Compare and import** lets you compare raw BINs without definitions, choose the donor table and review resampled values. Open files with unsupported XML checksum methods for read-only inspection.
- **Logger** keeps valid CSV channels when individual readings are malformed. Analyze fixed file selections during playback, choose optional filters and review custom correction targets. Limited injector changes require confirmation.
- **File recovery** lets you skip a failed save while keeping that ROM open.
- **Software updates** in the Help menu checks for a newer version once a day by default. Automatic downloads are optional. Installation always asks first.

## Getting started

**Upgrading from Beta 1?** Download Beta 2 manually once. Close the editor and Logger before installing. Keep a backup of your files and settings.

- **Windows 10 or 11, 64-bit** — Run the `windows-x64` installer or extract the entire x64 portable ZIP into a fresh folder and run `BimmerStein-Tuning-Suite.exe`.
- **Windows 10, 32-bit** — Run the `windows-x86` installer.
- **Windows 7 SP1, experimental** — Choose the matching `win7` installer. These builds require the Universal C Runtime and WebView2 109. Native Windows 7 operation remains unverified.

Setup installs for your Windows account. All builds require Microsoft Edge WebView2 Runtime and share the same Rust profile. The executables are unsigned. The in-app updater verifies signed release information and checks the downloaded package before use.

To explore without a vehicle, run `.\BimmerStein-Tuning-Suite.exe --demo` in PowerShell from the application folder. Press **Ctrl+L** for Logger and choose **More sources → Demo data**. Open **Help → User Manual** for the offline guide.

## Before using the preview

- Work on a copy. **Save** overwrites the selected file. Use **Save As** for a new file, then check the checksum status and reopen the result.
- Logger testing covers replay and simulation. Physical adapters and vehicle communication remain unverified. The suite does not flash ECUs.
- Testing across different Windows display scales and monitors is ongoing. Python plugins require the Python edition.
- Dyno results are estimates. Check the vehicle profile, gear and units before interpreting a run.
